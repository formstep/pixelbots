/**
 * The sites you let bots read are Chrome's own permissions for this
 * extension, one `https://*.<site>/*` for each: Chrome asks you as you add
 * one, and refuses the extension every other site.
 */

const NAME = /^(?:[a-z0-9-]+\.)+[a-z][a-z0-9-]*$/

/** The site you typed or pasted an address of, like `reddit.com`; null when it's neither. */
export function siteIn(typed) {
  const text = typed.trim().toLowerCase()
  const address = text.includes('://') ? text : `https://${text}`
  if (!URL.canParse(address)) return null
  const site = new URL(address).hostname.replace(/^www\./, '')
  return NAME.test(site) ? site : null
}

export function permissionFor(site) {
  return { origins: [`https://*.${site}/*`] }
}

/**
 * The ones among them where you let bots click and type. It's kept in this
 * extension, where only its settings page sets it.
 */
export async function switchedOn() {
  const [{ acts = [] }, listed] = await Promise.all([chrome.storage.local.get('acts'), sites()])
  return acts.filter((site) => listed.includes(site))
}

export async function switchOn(site, on) {
  const others = (await switchedOn()).filter((other) => other !== site)
  await chrome.storage.local.set({ acts: on ? [...others, site].sort() : others })
}

/** One you take away and add again starts as one bots only read. */
export async function forgetSwitches() {
  await chrome.storage.local.set({ acts: await switchedOn() })
}

/** Whether bots may click and type on `host`: of two sites it's under, the nearer one says. */
export async function mayAct(host) {
  const [listed, acts] = await Promise.all([sites(), switchedOn()])
  const [nearest] = listed.filter((site) => host === site || host.endsWith(`.${site}`)).sort((a, b) => b.length - a.length)
  return acts.includes(nearest)
}

/** The sites on your list, by name. */
export async function sites() {
  const { origins = [] } = await chrome.permissions.getAll()
  return origins.flatMap((origin) => /^https:\/\/\*\.([^/*]+)\/\*$/.exec(origin)?.[1] ?? []).sort()
}
