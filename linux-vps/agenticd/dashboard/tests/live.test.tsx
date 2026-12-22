// Renders the real dashboard against a running agenticd (see ../tests/e2e.sh).
// Needs AGENTICD_URL and AGENTICD_TOKEN, and a finished task to show.
import { render, screen, waitFor, fireEvent, within } from "@testing-library/react"
import { expect, test } from "vitest"
import App from "@/App"

const base = process.env.AGENTICD_URL!
const token = process.env.AGENTICD_TOKEN!
const realFetch = globalThis.fetch

globalThis.fetch = ((p: string, o: RequestInit = {}) =>
  realFetch(base + p, { ...o, headers: { ...(o.headers as Record<string, string>), authorization: `Bearer ${token}` } })) as typeof fetch

// The stream replays history first; for a finished task the JSON events endpoint holds the same list.
class TestEventSource {
  private l: Record<string, ((m: { data: string }) => void)[]> = {}
  constructor(path: string) {
    globalThis.fetch(path.replace("/stream", "/events")).then((r) => r.json()).then((evs: { kind: string }[]) =>
      evs.forEach((e) => (this.l[e.kind] ?? []).forEach((f) => f({ data: JSON.stringify(e) }))),
    )
  }
  addEventListener(k: string, f: (m: { data: string }) => void) {
    ;(this.l[k] ??= []).push(f)
  }
  close() {}
}
;(globalThis as any).EventSource = TestEventSource
;(globalThis as any).ResizeObserver = class { observe() {} unobserve() {} disconnect() {} }
Element.prototype.scrollIntoView = () => {}

test("shows the task timeline with thinking, tools, kernel processes and tokens", async () => {
  render(<App />)
  // Open the newest task in the list.
  await screen.findAllByText(/ago$/, {}, { timeout: 5000 })
  const item = document.querySelector("aside button.flex-col") as HTMLElement
  fireEvent.click(item)
  await screen.findByText("Finished", {}, { timeout: 5000 })
  const main = document.querySelector("main")!
  const text = main.textContent ?? ""
  expect(text).toContain("No system prompt")
  expect(text).toContain("Step 1")
  expect(text).toContain("Thinking")
  expect(text).toContain("git status --short")
  expect(text).toMatch(/Kernel processes · \d+/)
  expect(text).toMatch(/in \/ [\d,]+ out tokens/)
  expect(within(main).getAllByText("Raw").length).toBeGreaterThan(0)
  // The kernel process table lists the real commands.
  fireEvent.mouseDown(within(main).getAllByText(/Kernel processes/)[0])
  await waitFor(() => expect(main.textContent).toMatch(/\bgit\b.*status/))
}, 20000)
