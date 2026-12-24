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

/** The sites on your list, by name. */
export async function sites() {
  const { origins = [] } = await chrome.permissions.getAll()
  return origins.flatMap((origin) => /^https:\/\/\*\.([^/*]+)\/\*$/.exec(origin)?.[1] ?? []).sort()
}
