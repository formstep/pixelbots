/**
 * What a page says, read inside its own tab. This is the only code that Pixelbots
 * Reader runs in a page it reads, and it changes nothing there.
 *
 * Chrome sends this function's source alone into the tab
 * (`chrome.scripting.executeScript`), so it uses nothing from outside itself.
 */
export async function readPage(most, settle) {
  // Fields hold what someone typed; the others have no words to read.
  const SKIPPED = new Set(['script', 'style', 'noscript', 'template', 'iframe', 'svg', 'canvas', 'input', 'textarea', 'select'])

  const words = () => {
    let out = ''
    const newLine = () => {
      if (out !== '' && !out.endsWith('\n')) out += '\n'
    }
    const say = (text) => {
      const flat = text.replace(/\s+/g, ' ')
      out += out === '' || /\s$/.test(out) ? flat.trimStart() : flat
    }
    const inside = (element) => {
      const shadow = chrome.dom?.openOrClosedShadowRoot(element) ?? null
      if (shadow !== null) return shadow.childNodes
      const slotted = element.localName === 'slot' ? element.assignedNodes({ flatten: true }) : []
      return slotted.length > 0 ? slotted : element.childNodes
    }
    const walk = (node, style) => {
      if (out.length > most) return
      if (node.nodeType === Node.TEXT_NODE) {
        if (style.visibility !== 'visible') return
        if (style.whiteSpace.startsWith('pre')) out += node.data
        else say(node.data)
        return
      }
      if (node.nodeType !== Node.ELEMENT_NODE || SKIPPED.has(node.localName)) return
      const own = getComputedStyle(node)
      if (own.display === 'none') return
      const apart = own.display === 'table-cell' ? () => say(' ') : /^(?:inline|contents)/.test(own.display) ? () => undefined : newLine
      apart()
      const heading = /^h([1-6])$/.exec(node.localName)
      if (heading !== null) say(`${'#'.repeat(Number(heading[1]))} `)
      if (node.localName === 'li') say('- ')
      if (node.localName === 'a' && leadsOn(node)) link(node, own)
      else for (const child of inside(node)) walk(child, own)
      if (node.localName === 'time' && node.dateTime !== '') say(` (${node.dateTime})`)
      apart()
    }
    /** An address outside the page itself. */
    const leadsOn = (a) => /^https?:$/.test(a.protocol) && (a.hash === '' || a.href.split('#')[0] !== location.href.split('#')[0])
    const link = (a, own) => {
      const before = out
      out = ''
      for (const child of inside(a)) walk(child, own)
      const label = out.replace(/\s+/g, ' ').trim()
      out = before
      if (label !== '') say(`[${label}](${a.href})`)
    }
    if (document.body !== null) walk(document.body, getComputedStyle(document.body))
    return out.replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim().slice(0, most)
  }

  // A page that goes on to another one is read as it leaves.
  let leaves = false
  const leaving = new Promise((go) => {
    navigation.addEventListener('navigate', ({ destination, downloadRequest }) => {
      const page = !destination.sameDocument && downloadRequest === null && /^https?:/.test(destination.url)
      if (!page) return
      leaves = true
      go()
    })
  })

  // Some pages write their words once they've loaded: they're read when they
  // have stayed the same for two seconds, or after ten. One that's known to
  // take its time is given more (`settle`).
  const [still, longest] = settle === null ? [2, 10] : [settle, 40]
  let text = words()
  for (let same = 0, waited = 0; !leaves && same < still && waited < longest; waited += 1) {
    await Promise.race([leaving, new Promise((go) => setTimeout(go, 1000))])
    const now = words()
    same = now === text ? same + 1 : 0
    text = now
  }
  const [opened] = performance.getEntriesByType('navigation')
  return { url: location.href, title: document.title.slice(0, 300), status: opened?.responseStatus || null, text, leaves }
}
