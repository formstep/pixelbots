/**
 * Asks Forge what to do next, one thing at a time. A page to read is opened in
 * a tab of its own behind the others; its words are read and it's closed. A
 * step is taken in a tab that stays open (`tabs.js`): only on the sites you
 * switched on does one click or type (`act.js`).
 *
 * Forge is reached through `forged reader`, which Chrome starts (native
 * messaging): there's no open port, and no page can talk to this extension.
 */
import { readPage } from './page.js'
import { keepSwitched, sites, switchedOn } from './sites.js'
import { closeAll, closeIdle, closeTabs, steeredTabs, takeStep } from './tabs.js'

const HOST = 'local.forge.reader'
/** How long a page may take to load before it's read as it is. */
const LOAD_MS = 30_000
/** How long a page may take in all; Forge waits ten seconds more. */
const READ_MS = 50_000
/** How many pages may lead to one another by themselves, as one that says "One moment" does. */
const MOST_PAGES = 4
/** How long after a page is closed a file may still come of it, from a site that's slow to give it. */
const AFTER_MS = 60_000
const NO_PAGE = 'There’s no page to read: it’s a file, it’s empty, or it goes on to a site that isn’t on your list.'
/** The most characters read of a page. */
const MOST = 300_000

let forge = null
/** Why Forge isn't there, while it isn't. */
let trouble = null
/**
 * The page being read: its tab, what its site answered last, how many pages
 * the tab has loaded and whether no more will come (it's gone, or the last is
 * a file), what the last one said, and who's told of a change.
 */
let reading = null
/** When the last page was closed. */
let closed = 0

function connect() {
  // A page that an earlier connection asked for is read to its end first.
  if (forge !== null || reading !== null) return
  trouble = null
  const port = chrome.runtime.connectNative(HOST)
  forge = port
  port.onMessage.addListener((message) => hear(port, message))
  port.onDisconnect.addListener(() => {
    trouble ??= chrome.runtime.lastError?.message ?? 'Forge stopped.'
    forge = null
  })
  // Forge knows of no tab yet.
  void closeAll().finally(() => ask(port))
}

async function hear(port, { error, page, step, close = [] }) {
  if (error !== undefined) {
    trouble = error
    return
  }
  const { id } = page ?? step ?? {}
  if (id === undefined) {
    await closeTabs(close)
    await ask(port)
    return
  }
  const outcome = page === null ? await stepped(step) : await read(page.url, page.settle ?? null)
  await ask(port, { id, outcome })
  // Forge went meanwhile, and may be back.
  if (forge === null) connect()
}

/** Say what the last page said, to the connection that asked for it, and that the next one may come. */
async function ask(port, done) {
  const message = { profile: await profile(), sites: await sites(), acts: await switchedOn(), done }
  // It may have gone meanwhile; `onDisconnect` said so.
  if (forge === port) port.postMessage(message)
}

/** This Chrome profile's name to Forge, made up once. */
async function profile() {
  const kept = await chrome.storage.local.get('profile')
  if (kept.profile !== undefined) return kept.profile
  const made = crypto.randomUUID()
  await chrome.storage.local.set({ profile: made })
  return made
}

/** What's known of the page being read, or stepped in, from now on. */
function watched() {
  reading = { tab: null, answered: null, ended: false, loading: false, loads: 0, page: null, changed: () => undefined }
  return reading
}

/** What `work` gives; an error when it takes too long. */
async function inTime(work) {
  let timer
  const late = new Promise((_, fail) => {
    timer = setTimeout(() => fail(new Error(`It took over ${READ_MS / 1000} seconds.`)), READ_MS)
  })
  try {
    return await Promise.race([work, late])
  } finally {
    clearTimeout(timer)
  }
}

/** What came of a step, or why it wasn't taken. A tab that takes too long is closed: nothing gets it to let go. */
async function stepped(step) {
  const into = watched()
  try {
    const page = await inTime(takeStep(step, into, async () => {
      const tab = await blankTab(true)
      await keepToSites(tab)
      return tab
    }))
    return { page }
  } catch (error) {
    if (error.message.startsWith('It took over')) await closeTabs([step.tab])
    return { failed: error.message }
  } finally {
    reading = null
  }
}

/** The page at `url`, or why there's none. Whatever happens, it's said: Forge waits for it. */
async function read(url, settle) {
  const into = watched()
  try {
    await inTime(words(url, settle, into))
    return { page: into.page }
  } catch (error) {
    const { answered, page } = into
    // Chrome shows a page of its own for an error without words, and for a
    // site that isn't on the list. A page that was read counts unless the
    // one it went on to was refused.
    const least = page === null ? 300 : 400
    const wordless = answered !== null && answered.status >= least && answered.status !== page?.status
    if (wordless) return { page: { ...answered, title: '', text: '' } }
    if (page !== null) return { page }
    return { failed: error.message }
  } finally {
    // Not waited for: a page that hangs may not let go at once, and you may
    // have closed it.
    if (into.tab !== null) chrome.tabs.remove(into.tab).catch(() => undefined)
    closed = Date.now()
    reading = null
  }
}

/** Read the page at `url`, and the ones it goes on to by itself: the last one counts. */
async function words(url, settle, into) {
  into.tab = await blankTab(settle !== null)
  await keepToSites(into.tab)
  // The blank page loads too, and doesn't count.
  while ((await chrome.tabs.get(into.tab)).status !== 'complete') await new Promise((go) => setTimeout(go, 50))
  Object.assign(into, { loading: false, loads: 0 })
  await chrome.tabs.update(into.tab, { url })
  for (let pages = 1; pages <= MOST_PAGES; pages += 1) {
    await loaded(into, pages)
    // Chrome tells the address of a page on your sites, and of no other.
    const { url: at } = await chrome.tabs.get(into.tab)
    if (at === undefined && into.answered?.status < 300) throw new Error(NO_PAGE)
    // One that goes on before it's read may never answer: Chrome keeps it, stopped.
    const read = said(into.tab, settle)
    const first = pages < MOST_PAGES ? await Promise.race([read, loaded(into, pages + 1)]) : await read
    if (!first) continue
    const { leaves, ...page } = first
    into.page = page
    if (!leaves) return
  }
  if (into.page === null) throw new Error('The page went before it was read.')
}

/** What the page in `tab` says; nothing when it went before it was read. */
async function said(tab, settle) {
  try {
    const [read] = await chrome.scripting.executeScript({ target: { tabId: tab }, func: readPage, args: [MOST, settle] })
    return read?.result
  } catch (error) {
    if (!/^Frame with ID \d+ was removed/.test(error.message)) throw error
  }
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

/** Have Chrome open nothing in `tab`, nor in the ones bots steer, but your sites, wherever a page sends it. */
async function keepToSites(...tab) {
  const requestDomains = await sites()
  const tabIds = [...new Set([...tab, ...steeredTabs()])]
  if (requestDomains.length === 0) {
    await closeAll()
    throw new Error('There’s no site on Forge Reader’s list.')
  }
  if (tabIds.length === 0) return
  const pages = { tabIds, resourceTypes: ['main_frame'] }
  await chrome.declarativeNetRequest.updateSessionRules({
    removeRuleIds: [1, 2],
    addRules: [
      { id: 1, priority: 1, action: { type: 'block' }, condition: pages },
      { id: 2, priority: 2, action: { type: 'allow' }, condition: { ...pages, urlFilter: '|https://', requestDomains } },
    ],
  })
}

/** Wait until the tab has loaded `pages` pages, one took `LOAD_MS`, or there's none to wait for. */
function loaded(into, pages) {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, LOAD_MS)
    into.changed = () => {
      if (into.loads < pages && !into.ended) return
      clearTimeout(timer)
      resolve()
    }
    into.changed()
  })
}
chrome.tabs.onUpdated.addListener((tab, { status }) => {
  if (reading === null || tab !== reading.tab) return
  if (status === 'complete' && reading.loading) reading.loads += 1
  if (status !== undefined) reading.loading = status === 'loading'
  reading.changed()
})
chrome.tabs.onRemoved.addListener((tab) => {
  if (reading === null || tab !== reading.tab) return
  reading.ended = true
  reading.changed()
})

/** Note what the site answered, and where it sent Chrome on to. */
function answered({ tabId, url, redirectUrl, statusCode }) {
  if (reading !== null && tabId === reading.tab) reading.answered = { url: redirectUrl ?? url, status: statusCode }
}
/** Chrome takes no listener here while the list of sites is empty, so it's set again as one is added. */
function hearAnswers() {
  for (const event of [chrome.webRequest.onHeadersReceived, chrome.webRequest.onBeforeRedirect]) {
    event.removeListener(answered)
    event.addListener(answered, { urls: ['https://*/*'], types: ['main_frame'] })
  }
}
hearAnswers()
chrome.permissions.onAdded.addListener(hearAnswers)
// One you take away and add again starts as one bots only read.
chrome.permissions.onRemoved.addListener(async () => {
  await keepSwitched(await sites())
  await keepToSites().catch(() => undefined)
})

// A file, the address itself or one the page starts, would land in your
// Downloads.
chrome.downloads.onCreated.addListener(async ({ id, finalUrl }) => {
  if (reading === null && steeredTabs().length === 0 && Date.now() > closed + AFTER_MS) return
  if (reading !== null && finalUrl === reading.answered?.url) {
    reading.ended = true
    reading.changed()
  }
  await chrome.downloads.cancel(id)
  // A small one may be there already.
  await chrome.downloads.removeFile(id).catch(() => undefined)
  await chrome.downloads.erase({ id })
})

chrome.action.onClicked.addListener(() => chrome.runtime.openOptionsPage())
chrome.runtime.onMessage.addListener((_question, _sender, answer) => {
  connect()
  // Whether it's there shows a moment after it's asked.
  setTimeout(() => answer({ trouble }), 500)
  return true
})

// Each of these wakes this file, which connects as it starts. Chrome may
// forget the alarm as it's closed.
chrome.runtime.onStartup.addListener(connect)
chrome.alarms.onAlarm.addListener(() => {
  connect()
  void closeIdle()
})
void chrome.alarms.create('connect', { periodInMinutes: 0.5 })
connect()
