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
/** The most characters read of a page. */
const MOST = 300_000

let forge = null
/** Why Forge isn't there, while it isn't. */
let trouble = null
/** The address being opened. */
let opening = null

function connect() {
  if (forge !== null) return
  trouble = null
  forge = chrome.runtime.connectNative(HOST)
  forge.onMessage.addListener(hear)
  forge.onDisconnect.addListener(() => {
    trouble ??= chrome.runtime.lastError?.message ?? 'Forge stopped.'
    forge = null
  })
  void ask()
}

async function hear({ error, page }) {
  if (error !== undefined) trouble = error
  else if (page === null) await ask()
  else await ask({ id: page.id, outcome: await read(page.url) })
}

/** Say what the last page said, and that the next one may come. */
async function ask(done) {
  const message = { profile: await profile(), sites: await sites(), done }
  // Forge may have gone meanwhile; `onDisconnect` said so.
  forge?.postMessage(message)
}

/** This Chrome profile's name to Forge, made up once. */
async function profile() {
  const kept = await chrome.storage.local.get('profile')
  if (kept.profile !== undefined) return kept.profile
  const made = crypto.randomUUID()
  await chrome.storage.local.set({ profile: made })
  return made
}

async function read(url) {
  opening = new URL(url).href
  let tab = null
  try {
    tab = await openBehind(url)
    await loaded(tab.id)
    const [read] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: readPage, args: [MOST] })
    return { page: read.result }
  } catch (error) {
    return { failed: error.message }
  } finally {
    opening = null
    // You may have closed it.
    if (tab !== null) await chrome.tabs.remove(tab.id).catch(() => undefined)
  }
}

async function openBehind(url) {
  const [window] = await chrome.windows.getAll({ windowTypes: ['normal'] })
  if (window !== undefined) return chrome.tabs.create({ windowId: window.id, url, active: false })
  const made = await chrome.windows.create({ url, state: 'minimized' })
  return made.tabs[0]
}

function loaded(tabId) {
  return new Promise((resolve) => {
    const done = () => {
      clearTimeout(timer)
      chrome.tabs.onUpdated.removeListener(updated)
      chrome.tabs.onRemoved.removeListener(removed)
      resolve()
    }
    const updated = (id, { status }) => id === tabId && status === 'complete' && done()
    const removed = (id) => id === tabId && done()
    const timer = setTimeout(done, LOAD_MS)
    chrome.tabs.onUpdated.addListener(updated)
    chrome.tabs.onRemoved.addListener(removed)
    // It may have loaded before anyone listened.
    chrome.tabs.get(tabId).then((tab) => updated(tabId, tab), done)
  })
}

// An address that is a file would land in your Downloads.
chrome.downloads.onCreated.addListener(async ({ id, url, finalUrl }) => {
  if (opening === null || (url !== opening && finalUrl !== opening)) return
  await chrome.downloads.cancel(id)
  await chrome.downloads.erase({ id })
})

chrome.action.onClicked.addListener(() => chrome.runtime.openOptionsPage())
chrome.runtime.onMessage.addListener((_question, _sender, answer) => {
  connect()
  // Whether it's there shows a moment after it's asked.
  setTimeout(() => answer({ trouble }), 500)
  return true
})

// Each of these wakes this file, which connects as it starts.
chrome.runtime.onStartup.addListener(connect)
chrome.runtime.onInstalled.addListener(() => chrome.alarms.create('connect', { periodInMinutes: 0.5 }))
chrome.alarms.onAlarm.addListener(connect)
connect()
