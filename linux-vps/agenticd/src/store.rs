//! State directory: providers, tasks and their event logs.
//!
//! Layout (default `/var/lib/agenticos`):
//!   admin.token              access token for the API and web panel (0600)
//!   providers.json           providers with their keys (0600)
//!   tasks/<id>.json          task record
//!   tasks/<id>.events.jsonl  every step of the task, in order
//!   work/<id>/               the task's working copy when a git URL is given

use crate::events::{Event, now_ms};
use crate::providers::Provider;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, RwLock, broadcast, watch};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskMeta {
    pub id: String,
    pub prompt: String,
    pub repo: String,
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub system: Option<String>,
    pub max_steps: u32,
    pub status: TaskStatus,
    pub created_ms: u64,
    #[serde(default)]
    pub finished_ms: Option<u64>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub result: Option<String>,
}

pub struct TaskHandle {
    log: Mutex<(tokio::fs::File, u64)>,
    pub cancel_tx: watch::Sender<bool>,
}

pub struct Store {
    pub root: PathBuf,
    pub token: String,
    pub providers: RwLock<BTreeMap<String, Provider>>,
    pub tasks: RwLock<BTreeMap<String, TaskMeta>>,
    handles: Mutex<HashMap<String, Arc<TaskHandle>>>,
    pub events_tx: broadcast::Sender<Event>,
}

pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .with_context(|| format!("open {}", tmp.display()))?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

impl Store {
    pub fn open(root: impl Into<PathBuf>) -> Result<Arc<Self>> {
        let root = root.into();
        std::fs::create_dir_all(root.join("tasks"))?;
        std::fs::create_dir_all(root.join("work"))?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
        }

        let token_path = root.join("admin.token");
        let token = match std::fs::read_to_string(&token_path) {
            Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
            _ => {
                let t = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
                write_private(&token_path, t.as_bytes())?;
                t
            }
        };

        let providers: BTreeMap<String, Provider> = match std::fs::read(root.join("providers.json")) {
            Ok(b) => {
                let list: Vec<Provider> = serde_json::from_slice(&b).context("providers.json")?;
                list.into_iter().map(|p| (p.id.clone(), p)).collect()
            }
            Err(_) => BTreeMap::new(),
        };

        // Load task records. Anything left running by a previous process was interrupted.
        let mut tasks = BTreeMap::new();
        for entry in std::fs::read_dir(root.join("tasks"))? {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".json") || name.ends_with(".events.jsonl") {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let Ok(mut meta) = serde_json::from_slice::<TaskMeta>(&bytes) else { continue };
            if matches!(meta.status, TaskStatus::Running | TaskStatus::Queued) {
                meta.status = TaskStatus::Interrupted;
                meta.finished_ms = Some(now_ms());
                let _ = write_private(&path, &serde_json::to_vec_pretty(&meta)?);
            }
            tasks.insert(meta.id.clone(), meta);
        }

        let (events_tx, _) = broadcast::channel(4096);
        Ok(Arc::new(Self {
            root,
            token,
            providers: RwLock::new(providers),
            tasks: RwLock::new(tasks),
            handles: Mutex::new(HashMap::new()),
            events_tx,
        }))
    }

    pub async fn save_providers(&self) -> Result<()> {
        let list: Vec<Provider> = self.providers.read().await.values().cloned().collect();
        write_private(&self.root.join("providers.json"), &serde_json::to_vec_pretty(&list)?)
    }

    pub fn events_path(&self, id: &str) -> PathBuf {
        self.root.join("tasks").join(format!("{id}.events.jsonl"))
    }

    pub fn work_dir(&self, id: &str) -> PathBuf {
        self.root.join("work").join(id)
    }

    pub async fn save_task(&self, meta: &TaskMeta) -> Result<()> {
        let path = self.root.join("tasks").join(format!("{}.json", meta.id));
        write_private(&path, &serde_json::to_vec_pretty(meta)?)?;
        self.tasks.write().await.insert(meta.id.clone(), meta.clone());
        Ok(())
    }

    pub async fn update_task(&self, id: &str, f: impl FnOnce(&mut TaskMeta)) -> Result<TaskMeta> {
        let mut meta = self
            .tasks
            .read()
            .await
            .get(id)
            .cloned()
            .context("no such task")?;
        f(&mut meta);
        self.save_task(&meta).await?;
        Ok(meta)
    }

    /// Create the event log for a new task.
    pub async fn open_handle(&self, id: &str) -> Result<Arc<TaskHandle>> {
        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(self.events_path(id))
            .await?;
        let (cancel_tx, _) = watch::channel(false);
        let h = Arc::new(TaskHandle { log: Mutex::new((file, 0)), cancel_tx });
        self.handles.lock().await.insert(id.to_string(), h.clone());
        Ok(h)
    }

    pub async fn handle(&self, id: &str) -> Option<Arc<TaskHandle>> {
        self.handles.lock().await.get(id).cloned()
    }

    pub async fn drop_handle(&self, id: &str) {
        self.handles.lock().await.remove(id);
    }

    /// Append an event to the task's log and broadcast it, keeping strict order.
    pub async fn emit(&self, h: &TaskHandle, task_id: &str, kind: &str, data: Value) -> Event {
        let mut guard = h.log.lock().await;
        guard.1 += 1;
        let ev = Event {
            task_id: task_id.to_string(),
            seq: guard.1,
            ts_ms: now_ms(),
            kind: kind.to_string(),
            data,
        };
        if let Ok(mut line) = serde_json::to_vec(&ev) {
            line.push(b'\n');
            let _ = guard.0.write_all(&line).await;
            let _ = guard.0.flush().await;
        }
        let _ = self.events_tx.send(ev.clone());
        ev
    }

    /// Read a task's events with `seq > after`.
    pub async fn read_events(&self, id: &str, after: u64) -> Vec<Event> {
        let Ok(text) = tokio::fs::read_to_string(self.events_path(id)).await else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|l| serde_json::from_str::<Event>(l).ok())
            .filter(|e| e.seq > after)
            .collect()
    }
}
