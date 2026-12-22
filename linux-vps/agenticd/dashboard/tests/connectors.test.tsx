// Renders the Connectors dialog against a running agenticd with GitHub connected
// (see ../tests/github_e2e.sh). Skipped unless AGENTICD_GITHUB=1.
import { render, screen, fireEvent } from "@testing-library/react"
import { expect, test } from "vitest"
import App from "@/App"

const base = process.env.AGENTICD_URL!
const token = process.env.AGENTICD_TOKEN!
const realFetch = globalThis.fetch
globalThis.fetch = ((p: string, o: RequestInit = {}) =>
  realFetch(base + p, { ...o, headers: { ...(o.headers as Record<string, string>), authorization: `Bearer ${token}` } })) as typeof fetch
;(globalThis as any).ResizeObserver = class { observe() {} unobserve() {} disconnect() {} }
Element.prototype.scrollIntoView = () => {}

test.skipIf(process.env.AGENTICD_GITHUB !== "1")("Connectors shows the connected GitHub app and its installation", async () => {
  render(<App />)
  fireEvent.click(await screen.findByLabelText("Connectors", {}, { timeout: 5000 }))
  await screen.findByText("Connected", {}, { timeout: 5000 })
  expect(document.body.textContent).toContain("aos-test")
  expect(document.body.textContent).toContain("akash · selected repositories")
  expect(screen.getByText("Choose repositories").closest("a")?.getAttribute("href")).toContain("/apps/aos-test/installations/new")
}, 20000)
