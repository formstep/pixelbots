/**
 * What a bot does to a page: click an element, type into it, or press a key.
 * With `page.js` and `snapshot.js` this is all the code that Forge Reader
 * runs in a page.
 *
 * Chrome sends this function's source alone into the tab
 * (`chrome.scripting.executeScript`), so it uses nothing from outside itself.
 * It looks at the page's own address first, in one go with the act: a page
 * can't move on to another site in between. The elements are the ones the last
 * `snapshot.js` named here; a page loaded since has none of them.
 *
 * Gives `did`, or `refused` with why.
 */
export async function act(what, listed, switchedOn) {
  const no = (refused) => ({ refused })
  const host = location.hostname
  const [site] = listed.filter((name) => host === name || host.endsWith(`.${name}`)).sort((a, b) => b.length - a.length)
  if (location.protocol !== 'https:' || site === undefined || !switchedOn.includes(site)) {
    return no(`bots may not click or type on ${host}; only the person using Forge switches that on, in Forge Reader’s settings in Chrome`)
  }

  const [[kind, { element, text, key }]] = Object.entries(what)
  /** A field for a password or a payment card: those are for a person to fill in. */
  const forPeople = (el) => el.type === 'password' || /(?:^|\s)(?:cc-|current-password|new-password|one-time-code)/.test(el.getAttribute('autocomplete') ?? '')
  const NOT_FOR_BOTS = 'it’s a field for a password or a payment card, which Forge Reader never fills in'
  const takesText = (el) => el.isContentEditable || el.localName === 'textarea' || (el.localName === 'input' && ['email', 'number', 'search', 'tel', 'text', 'url'].includes(el.type))
  /** One that's set, never typed into: Chrome would put the words where the cursor was before. */
  const takesValue = (el) => el.localName === 'input' && ['color', 'date', 'datetime-local', 'month', 'range', 'time', 'week'].includes(el.type)
  /** As a person's typing at the cursor. Some editors take it from this event, which Chrome leaves out here. */
  const type = (el, words) => {
    const event = { inputType: 'insertText', data: words, bubbles: true, cancelable: true, composed: true }
    const taken = el.isContentEditable && !el.dispatchEvent(new InputEvent('beforeinput', event))
    return taken || document.execCommand('insertText', false, words)
  }
  const changed = (el) => {
    for (const kind of ['input', 'change']) el.dispatchEvent(new Event(kind, { bubbles: true, composed: true }))
  }
  /** What the element leads to opens in this tab, which Chrome keeps to your sites. */
  const stayHere = (el) => {
    const link = el.closest('a, area')
    if (link !== null) link.target = '_self'
    const form = el.form ?? el.closest('form')
    if (form !== null) form.target = '_self'
    if (el.hasAttribute('formtarget')) el.setAttribute('formtarget', '_self')
  }
  const click = (el) => {
    stayHere(el)
    const { left, top, width, height } = el.getBoundingClientRect()
    const at = { bubbles: true, cancelable: true, composed: true, view: window, clientX: left + width / 2, clientY: top + height / 2, button: 0, detail: 1 }
    const pointer = { ...at, pointerId: 1, pointerType: 'mouse', isPrimary: true }
    el.dispatchEvent(new PointerEvent('pointerdown', { ...pointer, buttons: 1 }))
    if (el.dispatchEvent(new MouseEvent('mousedown', { ...at, buttons: 1 }))) el.focus({ preventScroll: true })
    el.dispatchEvent(new PointerEvent('pointerup', pointer))
    el.dispatchEvent(new MouseEvent('mouseup', at))
    el.click()
  }

  if (kind === 'press') {
    if (key === 'Tab') return no('Tab moves nothing here: click the element you want')
    let on = document.activeElement ?? document.body
    while (on.shadowRoot?.activeElement) on = on.shadowRoot.activeElement
    const types = key.length === 1 || key === 'Space'
    if (types && forPeople(on)) return no(NOT_FOR_BOTS)
    const char = key === 'Space' ? ' ' : key
    const code = key.length > 1 ? key : /[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : /\d/.test(key) ? `Digit${key}` : ''
    const keyCode = { Enter: 13, Escape: 27, Backspace: 8, Delete: 46, Space: 32, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Home: 36, End: 35, PageUp: 33, PageDown: 34 }[key] ?? key.toUpperCase().charCodeAt(0)
    const event = { key: char, code, keyCode, which: keyCode, bubbles: true, cancelable: true, composed: true }
    if (key === 'Enter' || key === 'Space') stayHere(on)
    // A page that has its own use for the key says so; if not, what Chrome does for a person's is done here.
    if (on.dispatchEvent(new KeyboardEvent('keydown', event))) {
      const clicks = on.matches('button, summary, a[href], input:is([type=button], [type=submit], [type=reset], [type=image])')
      const ticks = on.matches('input:is([type=checkbox], [type=radio])')
      const page = document.scrollingElement ?? document.documentElement
      if (types && takesText(on)) type(on, char)
      else if (key === 'Space' && (ticks || (clicks && on.localName !== 'a'))) on.click()
      else if (key === 'Enter' && clicks) on.click()
      else if (key === 'Enter' && on.isContentEditable) document.execCommand('insertParagraph')
      else if (key === 'Enter' && on.localName === 'textarea') document.execCommand('insertText', false, '\n')
      else if (key === 'Enter' && on.form) {
        const button = [...on.form.elements].find((el) => el.type === 'submit' && !el.disabled)
        if (button === undefined) on.form.requestSubmit()
        else {
          stayHere(button)
          button.click()
        }
      } else if (key === 'Backspace' && takesText(on)) document.execCommand('delete')
      else if (key === 'Delete' && takesText(on)) document.execCommand('forwardDelete')
      else if (!takesText(on)) {
        const by = { ArrowUp: -40, ArrowDown: 40, PageUp: -innerHeight * 0.9, PageDown: innerHeight * 0.9, Space: innerHeight * 0.9, Home: -page.scrollHeight, End: page.scrollHeight }[key]
        if (by !== undefined) page.scrollBy({ top: by, behavior: 'instant' })
      }
    }
    on.dispatchEvent(new KeyboardEvent('keyup', event))
    return { did: `Pressed ${key}.` }
  }

  const ref = `@e${element}`
  if (globalThis.__forge === undefined) return no('this page has no snapshot yet: run `forge browser chrome snapshot` for its refs')
  const el = globalThis.__forge.refs.get(element)?.deref()
  if (el === undefined || !el.isConnected) return no(`${ref} isn’t on the page anymore: take a new snapshot`)
  el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' })
  const { width, height } = el.getBoundingClientRect()
  if (width === 0 || height === 0) return no(`${ref} takes no room on the page`)
  if (el.disabled) return no(`${ref} is disabled`)
  if (el.type === 'file') return no(`${ref} picks a file, which Forge Reader never does`)

  if (kind === 'click') {
    click(el)
    return { did: `Clicked ${ref}.` }
  }
  if (forPeople(el)) return no(`${ref}: ${NOT_FOR_BOTS}`)
  if (el.localName === 'select') {
    const option = [...el.options].find((o) => o.text.trim() === text || o.value === text)
    if (option === undefined) return no(`${ref} has no option ${JSON.stringify(text)}`)
    el.value = option.value
    changed(el)
    return { did: `Chose ${JSON.stringify(text)} in ${ref}.` }
  }
  if (!takesText(el) && !takesValue(el)) return no(`${ref} doesn’t take text; click it instead`)
  el.focus({ preventScroll: true })
  if (el.isContentEditable) {
    getSelection().selectAllChildren(el)
    type(el, text)
    // An editor may show it a moment later.
    await new Promise((go) => setTimeout(go, 100))
    const flat = (words) => words.replace(/\s+/g, ' ').trim()
    if (flat(el.innerText) !== flat(text)) return no(`${ref} took it otherwise; it holds ${JSON.stringify(flat(el.innerText).slice(0, 200))}`)
    return { did: `Filled ${ref}.` }
  }
  const focused = el.getRootNode().activeElement === el
  if (takesText(el) && focused) {
    el.select()
    type(el, text)
  }
  if (el.value !== text) {
    el.value = text
    changed(el)
    if (el.value !== text) return no(`${ref} doesn’t take that text; it holds ${JSON.stringify(el.value.slice(0, 200))}`)
  }
  return { did: `Filled ${ref}.` }
}
