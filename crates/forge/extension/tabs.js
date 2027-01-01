/**
 * The tabs that bots have in Chrome, and what Chrome opens in them. One to
 * read a page in is closed once it's read. One that bots steer stays open
 * under the name its run gave it, until the run ends, nobody has used it for a
 * while, or Pixelbots goes.
 */
import { act } from './act.js'
import { mayAct, sites, switchedOn } from './sites.js'

/** How long a tab nobody uses stays open. */
const IDLE_MS = 10 * 60_000
/** How long a page may take to load before it's used as it is. */
export const LOAD_MS = 30_000
/** How long after a click a page may still open a tab because of it. */
const OPENS_MS = 1_000

/** The tabs to read a page in that aren't closed yet. */
const reads = new Set()
/**
 * Each steered tab's id, which sites its last step may lead it to (`listed`,
 * or `switched_on`: only the ones where bots may act), and when that was, by
 * its name.
 */
const open = new Map()
/** The act under way, or just done, with the tab it's in. */
let acting = null

export function steeredTabs() {
  return [...open.values()].map(({ tab }) => tab)
}

/**
 * Chrome may stop this extension and start it again, which forgets `open`: the
 * ids are kept until the tabs are closed. You may load it anew too, which also
 * forgets what's kept for the session.
 */
function keepNote() {
  const note = { steered: steeredTabs() }
  return Promise.all([chrome.storage.session.set(note), chrome.storage.local.set(note)])
}

/** Close the tabs that an extension from before this one left, as `kept` has them. */
async function closeLeft(kept) {
  const { steered = [] } = await kept.get('steered')
  await Promise.all(steered.filter((tab) => !steeredTabs().includes(tab)).map((tab) => chrome.tabs.remove(tab).catch(() => undefined)))
}
chrome.runtime.onInstalled.addListener(({ reason }) => {
  if (reason === 'update') void closeLeft(chrome.storage.local)
})
// Chrome closed them as it was closed, and may give one's id to another tab after it crashed.
chrome.runtime.onStartup.addListener(() => chrome.storage.local.set({ steered: [] }))

export async function closeTabs(names) {
  if (names.length === 0) return
  const closing = names.flatMap((name) => open.get(name)?.tab ?? [])
  for (const name of names) open.delete(name)
  await keepNote()
  // You may have closed one.
  await Promise.all(closing.map((tab) => chrome.tabs.remove(tab).catch(() => undefined)))
}

/** Close every steered tab, the ones of before this extension was stopped too. */
export async function closeAll() {
  await closeLeft(chrome.storage.session)
  await closeTabs([...open.keys()])
}

export function closeIdle() {
  const since = Date.now() - IDLE_MS
  return closeTabs([...open].filter(([, { used }]) => used < since).map(([name]) => name))
}

/**
 * A new tab: behind the others, or `shown` in its window, for a page that
 * writes its words only while it's in view. Neither brings the window forward.
 */
async function blankTab(shown) {
  const blank = { url: 'about:blank' }
  const windows = await chrome.windows.getAll({ windowTypes: ['normal'] })
  const window = windows.find(({ state }) => !shown || state !== 'minimized')
  if (window !== undefined) return (await chrome.tabs.create({ ...blank, windowId: window.id, active: shown })).id
  return (await chrome.windows.create({ ...blank, ...(shown ? { focused: false } : { state: 'minimized' }) })).tabs[0].id
}

/** A blank tab to read a page in, which Chrome keeps to your sites. */
export async function tabToRead(shown) {
  const tab = await blankTab(shown)
  reads.add(tab)
  try {
    await keepToSites()
    return tab
  } catch (error) {
    // Nobody hears of it, so nobody else closes it.
    await chrome.tabs.remove(tab)
    throw error
  }
}

let keeping = Promise.resolve()
/**
 * Have Chrome open nothing in these tabs but your sites, wherever a page sends
 * them, as the sites, your switches and the tabs are now.
 */
export function keepToSites() {
  // One after another, so that the last one holds.
  keeping = keeping.catch(() => undefined).then(setRules)
  return keeping
}

async function setRules() {
  const [listed, acts, before] = await Promise.all([sites(), switchedOn(), chrome.declarativeNetRequest.getSessionRules()])
  const steered = steeredTabs()
  const anyListed = [...open.values()].filter(({ reach }) => reach === 'listed').map(({ tab }) => tab)
  const all = [...reads, ...steered]
  const rule = (type, priority, tabIds, there = {}) =>
    tabIds.length === 0 ? [] : [{ action: { type }, priority, condition: { tabIds, resourceTypes: ['main_frame'], ...there } }]
  const rules = listed.flatMap((site) => {
    const there = { urlFilter: '|https://', requestDomains: [site] }
    // The longer name is the nearer of two that an address is under.
    const priority = 1 + site.length
    if (acts.includes(site)) return rule('allow', priority, all, there)
    // Of two with one priority, `allow` holds. A form's words are sent only to where bots may type.
    return [
      ...rule('allow', priority, [...reads], there),
      ...rule('block', priority, steered, there),
      ...rule('allow', priority, anyListed, { ...there, requestMethods: ['get'] }),
    ]
  })
  await chrome.declarativeNetRequest.updateSessionRules({
    removeRuleIds: before.map(({ id }) => id),
    addRules: [...rule('block', 1, all), ...rules].map((one, i) => ({ id: i + 1, ...one })),
  })
  if (listed.length > 0) return
  await closeAll()
  throw new Error('There’s no site on the Pixelbots extension’s list.')
}

/**
 * Take a step in the tab of that name and say what page it's on then, and what
 * came of it. `into` hears what the tab's sites answer meanwhile.
 */
export async function takeStep({ tab: name, reach, what }, into) {
  const own = open.get(name)
  if (own === undefined && what.goto === undefined) throw new Error('There’s no page open in Chrome any more: `goto` one.')
  const tab = own?.tab ?? (await blankTab(true))
  into.tab = tab
  open.set(name, { tab, reach, used: Date.now() })
  await keepNote()
  await keepToSites()
  if (what.goto !== undefined) {
    await chrome.tabs.update(tab, { url: what.goto.url, active: true })
    await settled(tab)
    return where(into, '')
  }
  await chrome.tabs.update(tab, { active: true })
  const { hostname } = new URL((await where(into, '')).url)
  const acts = await mayAct(hostname)
  if (what === 'snapshot') {
    await inPage(tab, { func: showFields, args: [acts ? hostname : null] })
    return where(into, await inPage(tab, { files: ['snapshot.js'] }))
  }
  if (!acts) throw new Error(`bots may not click or type on ${hostname}; only the person using Pixelbots switches that on, in the Pixelbots extension’s settings in Chrome`)
  const { did, refused } = await acted(tab, what, hostname)
  if (refused !== undefined) throw new Error(refused)
  await settled(tab)
  return where(into, did)
}

/** Have `snapshot.js` say what fields hold, if the page is still on `host`. */
function showFields(host) {
  globalThis.forgeShows = location.hostname === host
  return true
}

async function acted(tab, what, host) {
  const own = { tab }
  acting = own
  try {
    return await inPage(tab, { func: act, args: [what, host] })
  } finally {
    setTimeout(() => {
      if (acting === own) acting = null
    }, OPENS_MS)
  }
}

async function inPage(tab, script) {
  const [{ result } = {}] = await chrome.scripting.executeScript({ target: { tabId: tab }, ...script })
  if (result === undefined || result === null) throw new Error('The page went on before it could be used: take a snapshot.')
  return result
}

/** The page the tab is on; where its site sent it, if Chrome opened none there. */
async function where({ tab, answered }, text) {
  // Chrome runs nothing in a page that isn't on your sites, nor in its own that says it kept the tab from one.
  const page = { target: { tabId: tab }, func: () => location.protocol, injectImmediately: true }
  const [there] = await chrome.scripting.executeScript(page).catch(() => [])
  const { url, title = '' } = await chrome.tabs.get(tab)
  if (there?.result === 'https:' && url !== undefined) return { url, title, status: answered?.status ?? null, text }
  if (answered?.status >= 300) return { ...answered, title: '', text: '' }
  throw new Error('The tab shows no page: Chrome kept it from a site that bots may not open from there, or there’s none to show.')
}

/** Wait until the tab has loaded what was just set off, and for a moment more. */
async function settled(tab) {
  const end = Date.now() + LOAD_MS
  for (let still = 0; still < 3 && Date.now() < end; ) {
    await new Promise((go) => setTimeout(go, 200))
    const { status, pendingUrl } = await chrome.tabs.get(tab)
    still = status === 'complete' && pendingUrl === undefined ? still + 1 : 0
  }
}

chrome.tabs.onRemoved.addListener((tab) => {
  reads.delete(tab)
  for (const [name, one] of open) if (one.tab === tab) open.delete(name)
  void keepNote()
})
// A tab that a page opens as a bot clicks isn't kept to your sites, so it's
// closed. One you open yourself names the tab in front as its opener too, so
// that's all that counts; what a page opens by itself, Chrome blocks.
chrome.tabs.onCreated.addListener(({ id, openerTabId }) => {
  if (acting !== null && openerTabId === acting.tab) chrome.tabs.remove(id).catch(() => undefined)
})
