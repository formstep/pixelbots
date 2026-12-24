/**
 * The tabs that bots steer: each stays open under the name its run gave it,
 * until the run ends, nobody has used it for a while, or Forge goes.
 */
import { act } from './act.js'
import { sites, switchedOn } from './sites.js'

/** How long a tab nobody uses stays open. */
const IDLE_MS = 10 * 60_000
/** How long a step waits for the page to load. */
const LOAD_MS = 30_000

/** Each open tab's id and when it was last used, by its name. */
const open = new Map()
/** The tab a step is taken in now. */
let stepping = null

export function steeredTabs() {
  return [...open.values()].map(({ tab }) => tab)
}

/** Chrome may stop this extension and start it again, which forgets `open`: their ids are kept until it's closed. */
function keepNote() {
  return chrome.storage.session.set({ steered: steeredTabs() })
}

export async function closeTabs(names) {
  const closing = names.flatMap((name) => open.get(name)?.tab ?? [])
  for (const name of names) open.delete(name)
  await keepNote()
  // You may have closed one.
  await Promise.all(closing.map((tab) => chrome.tabs.remove(tab).catch(() => undefined)))
}

/** Close every tab, the ones of before Chrome stopped this extension too. */
export async function closeAll() {
  const { steered = [] } = await chrome.storage.session.get('steered')
  await Promise.all(steered.filter((tab) => !steeredTabs().includes(tab)).map((tab) => chrome.tabs.remove(tab).catch(() => undefined)))
  await closeTabs([...open.keys()])
}

export function closeIdle() {
  const since = Date.now() - IDLE_MS
  return closeTabs([...open].filter(([, { used }]) => used < since).map(([name]) => name))
}

/**
 * Take a step in the tab `name` and say what page it's on then, and what came
 * of it. `into` hears what the tab's sites answer meanwhile; `newTab` opens a
 * blank tab that Chrome keeps to your sites.
 */
export async function takeStep(step, into, newTab) {
  try {
    return await take(step, into, newTab)
  } finally {
    stepping = null
  }
}

async function take({ tab: name, what }, into, newTab) {
  const own = open.get(name)
  if (what.goto !== undefined) {
    into.tab = own?.tab ?? (await newTab())
    open.set(name, { tab: into.tab, used: Date.now() })
    await keepNote()
    await chrome.tabs.update(into.tab, { url: what.goto.url, active: true })
    await loaded(into.tab)
    return where(into, '')
  }
  if (own === undefined) throw new Error('There’s no page open in Chrome any more: `goto` one.')
  own.used = Date.now()
  into.tab = stepping = own.tab
  await chrome.tabs.update(into.tab, { active: true })
  // On another site Chrome runs none of this extension's code.
  await where(into, '')
  if (what === 'snapshot') return where(into, await inPage(into.tab, { files: ['snapshot.js'] }))
  const { did, refused } = await inPage(into.tab, { func: act, args: [what, await sites(), await switchedOn()] })
  if (refused !== undefined) throw new Error(`${refused}.`)
  await loaded(into.tab)
  return where(into, did)
}

async function inPage(tab, script) {
  const [{ result } = {}] = await chrome.scripting.executeScript({ target: { tabId: tab }, ...script })
  if (result === undefined || result === null) throw new Error('The page went on before it could be used: take a snapshot.')
  return result
}

/** The page the tab is on; where its site sent it, if that isn't one of yours. */
async function where({ tab, answered }, text) {
  const { url, title = '' } = await chrome.tabs.get(tab)
  // Chrome tells the address of a page on your sites, and of no other.
  if (url !== undefined && url.startsWith('https:')) return { url, title, status: answered?.status ?? null, text }
  if (answered?.status >= 300) return { ...answered, title: '', text: '' }
  throw new Error('The tab is on no page of your sites: Chrome kept it from one that isn’t on your list, or there’s none to show.')
}

/** Wait until the tab has loaded what was just set off, and for a moment more. */
async function loaded(tab) {
  const end = Date.now() + LOAD_MS
  for (let still = 0; still < 3 && Date.now() < end; ) {
    await new Promise((go) => setTimeout(go, 200))
    const { status, pendingUrl } = await chrome.tabs.get(tab)
    still = status === 'complete' && pendingUrl === undefined ? still + 1 : 0
  }
}

chrome.tabs.onRemoved.addListener((tab) => {
  for (const [name, one] of open) if (one.tab === tab) open.delete(name)
  void keepNote()
})
// A tab that a page opens as a bot clicks isn't kept to your sites, so it's
// closed. One you open yourself names the tab in front as its opener too, so
// that's all that counts; what a page opens by itself, Chrome blocks.
chrome.tabs.onCreated.addListener(({ id, openerTabId }) => {
  if (stepping !== null && openerTabId === stepping) chrome.tabs.remove(id).catch(() => undefined)
})
