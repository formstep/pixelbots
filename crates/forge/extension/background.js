/**
 * Asks Forge which page to read next, opens it in a tab of its own behind
 * the others, reads its words and closes it, one page at a time. Forge can
 * tell it an address and nothing else.
 *
 * Forge is reached through `forged reader`, which Chrome starts (native
 * messaging): there's no open port, and no page can talk to this extension.
 */
import { readPage } from './page.js'
import { sites } from './sites.js'

const HOST = 'local.forge.reader'
/** How long a page may take to load before it's read as it is. */
const LOAD_MS = 30_000
/** How long a page may take in all; Forge waits ten seconds more. */
const READ_MS = 50_000
/** The most characters read of a page. */
const MOST = 300_000

let forge = null
/** Why Forge isn't there, while it isn't. */
let trouble = null
/**
 * The page being read: its tab, what its site answered last, whether a file
 * came of it, and what ends the wait for it to load.
 */
let reading = null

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
  void ask(port)
}

async function hear(port, { error, page }) {
  if (error !== undefined) trouble = error
  else if (page === null) await ask(port)
  else await ask(port, { id: page.id, outcome: await read(page.url) })
}

/** Say what the last page said, to the connection that asked for it, and that the next one may come. */
async function ask(port, done) {
  const message = { profile: await profile(), sites: await sites(), done }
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

/** The page at `url`, or why there's none. Whatever happens, it's said: Forge waits for it. */
async function read(url) {
  reading = { tab: null, answered: null, file: false, loaded: () => undefined }
  let timer
  const late = new Promise((_, fail) => {
    timer = setTimeout(() => fail(new Error(`It took over ${READ_MS / 1000} seconds.`)), READ_MS)
  })
  try {
    return { page: await Promise.race([words(url, reading), late]) }
  } catch (error) {
    const { answered, file } = reading
    if (file) return { failed: 'It’s a file, and Forge Reader keeps none.' }
    // Chrome shows a page of its own for an error without words, and for a
    // site that isn't on the list.
    if (answered !== null && answered.status >= 300) return { page: { ...answered, title: '', text: '' } }
    return { failed: error.message }
  } finally {
    clearTimeout(timer)
    // Not waited for: a page that hangs may not let go at once, and you may
    // have closed it.
    if (reading.tab !== null) chrome.tabs.remove(reading.tab).catch(() => undefined)
    reading = null
  }
}

async function words(url, into) {
  into.tab = await blankTab()
  await keepToSites(into.tab)
  await load(into, url)
  const [read] = await chrome.scripting.executeScript({ target: { tabId: into.tab }, func: readPage, args: [MOST] })
  if (!read?.result) throw new Error('The page went before it was read.')
  return read.result
}

/** A new tab behind the others. */
async function blankTab() {
  const blank = { url: 'about:blank' }
  const [window] = await chrome.windows.getAll({ windowTypes: ['normal'] })
  if (window !== undefined) return (await chrome.tabs.create({ ...blank, windowId: window.id, active: false })).id
  return (await chrome.windows.create({ ...blank, state: 'minimized' })).tabs[0].id
}

/** Have Chrome open nothing in `tab` but your sites, wherever a page sends it. */
async function keepToSites(tab) {
  const pages = { tabIds: [tab], resourceTypes: ['main_frame'] }
  await chrome.declarativeNetRequest.updateSessionRules({
    removeRuleIds: [1, 2],
    addRules: [
      { id: 1, priority: 1, action: { type: 'block' }, condition: pages },
      { id: 2, priority: 2, action: { type: 'allow' }, condition: { ...pages, urlFilter: '|https://', requestDomains: await sites() } },
    ],
  })
}

/** Open `url` in the tab, until it has loaded, has taken `LOAD_MS`, is a file, or the tab is gone. */
function load(into, url) {
  const { tab } = into
  return new Promise((resolve, reject) => {
    let started = false
    const done = () => {
      clearTimeout(timer)
      chrome.tabs.onUpdated.removeListener(updated)
      chrome.tabs.onRemoved.removeListener(removed)
      resolve()
    }
    const updated = (id, { status }) => {
      if (id !== tab) return
      // The blank page may say only now that it has loaded.
      if (status === 'loading') started = true
      if (status === 'complete' && started) done()
    }
    const removed = (id) => id === tab && done()
    const timer = setTimeout(done, LOAD_MS)
    into.loaded = done
    chrome.tabs.onUpdated.addListener(updated)
    chrome.tabs.onRemoved.addListener(removed)
    chrome.tabs.update(tab, { url }).catch((error) => {
      done()
      reject(error)
    })
  })
}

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

// A file, the address itself or one the page starts, would land in your
// Downloads.
chrome.downloads.onCreated.addListener(async ({ id }) => {
  if (reading === null) return
  reading.file = true
  reading.loaded()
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
chrome.alarms.onAlarm.addListener(connect)
void chrome.alarms.create('connect', { periodInMinutes: 0.5 })
connect()
