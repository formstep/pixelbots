/** The settings page: which sites bots may read, where they may act, and whether Pixelbots is there. */
import { permissionFor, siteIn, sites, switchedOn, switchOn } from './sites.js'

const at = (id) => document.getElementById(id)

async function showSites() {
  const [listed, acts] = await Promise.all([sites(), switchedOn()])
  const rows = listed.map((site) => {
    const row = document.createElement('li')
    const name = document.createElement('span')
    name.className = 'site'
    name.textContent = site
    const label = document.createElement('label')
    const act = document.createElement('input')
    act.type = 'checkbox'
    act.checked = acts.includes(site)
    act.setAttribute('aria-label', `Bots may click and type on ${site}`)
    act.addEventListener('change', () => switchOn(site, act.checked))
    label.append(act, 'Click and type')
    const remove = document.createElement('button')
    remove.textContent = 'Remove'
    remove.setAttribute('aria-label', `Remove ${site}`)
    remove.addEventListener('click', () => chrome.permissions.remove(permissionFor(site)))
    row.append(name, label, remove)
    return row
  })
  if (rows.length === 0) {
    const none = document.createElement('li')
    none.className = 'muted'
    none.textContent = 'None yet. Bots can’t read anything here.'
    rows.push(none)
  }
  at('sites').replaceChildren(...rows)
}

async function showState() {
  const { trouble } = await chrome.runtime.sendMessage('state')
  at('state').className = trouble === null ? '' : 'off'
  at('state').textContent = trouble === null ? 'Connected to Pixelbots.' : `Not connected to Pixelbots: ${trouble} It tries again every half minute.`
}

at('add').addEventListener('submit', async (event) => {
  event.preventDefault()
  const site = siteIn(at('site').value)
  at('problem').textContent = site === null ? 'That isn’t a site. Write its name, like example.com.' : ''
  if (site === null) return
  // Chrome asks you, which it does only right after a click or Enter.
  if (await chrome.permissions.request(permissionFor(site))) at('site').value = ''
})

chrome.permissions.onAdded.addListener(showSites)
chrome.permissions.onRemoved.addListener(showSites)
chrome.storage.onChanged.addListener(showSites)
void showSites()
void showState()
setInterval(showState, 5_000)
