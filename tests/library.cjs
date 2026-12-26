// Run with node tests/library.cjs. Exercise the embedded UI without a WebView.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
const html = fs.readFileSync(__dirname + '/../src/index.html', 'utf8')
const styles = html.split('<style>')[1].split('</style>')[0]
const root = styles.match(/:root\s*\{([^}]+)\}/)[1]
for (const [, name] of styles.matchAll(/var\((--[\w-]+)\)/g)) {
  assert.ok(root.includes(name + ':'), 'Missing theme variable ' + name)
}
function row(){
  return {children:[],previousElementSibling:{},insertBefore(node,before){
    node.remove?.()
    const list=this.children
    list.splice(before?list.indexOf(before):list.length,0,node)
    node.remove=()=>list.splice(list.indexOf(node),1)
  }}
}
const main = {
  querySelector(key){return this[key]},
  set innerHTML(html){
    this.firstElementChild={outerHTML:html}
    this['.shelf']=html.includes('class="shelf"')?row():null
    this['.episodes']=row()
  },
  get innerHTML(){
    const tiles=key=>this[key]?.children.map(node=>node.tileHtml).join('')||''
    return this.firstElementChild.outerHTML+tiles('.episodes')+'<div class="shelf">'+tiles('.shelf')
  }
}, query = { value: '' }, dialog = { close() {}, showModal() {} }
const elements = { '#profile': {options:[{},{},{}],setAttribute(){}}, main, dialog, '#query': query, '#notice': {}, '.caption': {} }
const messages = []
const listeners = {}
const ui = vm.createContext({
  document: { createElement:()=>({content:{firstElementChild:{}}}), querySelector: key => elements[key], querySelectorAll: () => [] },
  window: { innerWidth: 1024, innerHeight: 700, ipc: { postMessage(s) { messages.push(JSON.parse(s)) } },
    addEventListener(type, fn, capture) { if (capture) listeners[type] = fn } },
  setTimeout: () => 1, clearTimeout() {}, scrollTo() {}
})
vm.runInContext(html.split('<script>')[1].split('</script>')[0], ui)
ui.setMaximized(false)
assert.match(elements['.caption'].innerHTML, /Maximize/)
assert.equal(ui.edgeAt({ clientX: 1023, clientY: 699 }), 'se')
ui.setMaximized(true)
assert.match(elements['.caption'].innerHTML, /Restore/)
assert.equal(ui.edgeAt({ clientX: 1, clientY: 1 }), '')
vm.runInContext("windowAction('minimize')", ui)
assert.deepEqual(messages.at(-1), { chrome: 'minimize' })
const beforePin = messages.length
for (const type of ['mousedown', 'click', 'dblclick']) {
  let stopped = false
  listeners[type]({ button: 0, ctrlKey: true, preventDefault() {}, stopImmediatePropagation() { stopped = true } })
  assert.ok(stopped)
  listeners[type]({ button: 0, ctrlKey: false })
}
assert.deepEqual(messages.slice(beforePin), [{ chrome: 'pin' }])
function episode(season, episode, history = [0, 0, false]) {
  const media = {
    name: { season, episode, title: 'Series' }, scope: 'show:series',
    path: season + '-' + episode, duration: 1800, info: {}, tracks: []
  }
  ui.receive({ media, history, selection: [-1, -1] })
}
episode(2, 9)
episode(1, 7)
for (let i = 1; i <= 8; i++) episode(2, i)
ui.receive({ finished: true })
assert.equal(main.innerHTML.split('<div class="shelf">')[0].match(/Preview hidden/g).length, 9)
const stable=main['.episodes'].children[1]
const changed=main['.episodes'].children[8]
episode(2, 8, [30, 10, false])
ui.receive({ finished: true })
assert.equal(main.innerHTML.split('<div class="shelf">')[0].match(/Preview hidden/g).length, 1)
assert.equal(main['.episodes'].children[1], stable)
assert.notEqual(main['.episodes'].children[8], changed)
assert.match(main.innerHTML, /Resume at 00:30/)
assert.doesNotMatch(main.innerHTML, /<select/)
ui.trackMenu(9)
assert.equal(dialog.innerHTML.match(/<select/g).length, 2)
episode(2, 2, [15, 20, false])
ui.receive({ finished: true })
query.value = 'S02E07'
ui.draw()
assert.doesNotMatch(main.innerHTML, /hero spoiler/)
query.value = 'S02E09'
ui.draw()
assert.match(main.innerHTML, /hero spoiler/)
episode(2, 9, [0, 30, true])
ui.receive({ finished: true })
assert.doesNotMatch(main.innerHTML, /Preview hidden/)

// Native desktop frames use the system window buttons and standalone mpv controls.
const caption = { style: {} }
const desktop = vm.createContext({
  ...ui,
  window: { ...ui.window, nativeFrame: true },
  document: {
    ...ui.document, documentElement: {},
    querySelector: key => key === '.caption' ? caption : elements[key]
  }
})
elements['#language'] = {}
elements['#folders'] = { setAttribute() {} }
vm.runInContext(html.split('<script>')[1].split('</script>')[0], desktop)
desktop.receive({ ru: false })
assert.equal(caption.style.display, 'none')
assert.equal(desktop.edgeAt({ clientX: 1, clientY: 1 }), '')
assert.equal(elements['#language'].title, 'Switch language')
desktop.receive({
  media: { path: 'example', name: { title: 'Example' }, info: {},
    tracks: [{ kind: 'audio', lang: 'uk' }] },
  history: [0, 0, false], selection: [0, -1]
})
desktop.info(0)
assert.match(dialog.innerHTML, /Ukrainian/)
assert.match(dialog.innerHTML, /Q — Quit/)
assert.doesNotMatch(dialog.innerHTML, /\p{Script=Cyrillic}/u)

// Windows rebuilds the page after Efficiency playback, without rescanning folders.
const state = { mode: 2, selected: '2-7', query: 'S02E07', x: 120, y: 310 }
let scroll
const restored = vm.createContext({
  ...ui, window: { ...ui.window, libraryReturn: { state, maximized: true } },
  document: { ...ui.document, documentElement: {} },
  scrollTo(x, y) { scroll = [x, y] }
})
elements['.episodes'] = {}
vm.runInContext(html.split('<script>')[1].split('</script>')[0], restored)
assert.equal(messages.at(-1).action, 'restore')
restored.receive({ ru: true, profile: 'efficiency' })
restored.receive({ media: { name: {season:2,episode:7,title:'Series'}, scope:'show:series',
  path:'2-7',duration:1800,info:{},tracks:[] }, history:[30,10,false],selection:[-1,-1] })
restored.receive({ finished: true })
assert.equal(elements['#profile'].value, 'efficiency')
assert.equal(elements['#profile'].options[0].textContent, 'Экономия')
assert.equal(query.value, state.query)
assert.deepEqual(scroll, [0, state.y])
assert.equal(elements['.episodes'].scrollLeft, state.x)
assert.equal(vm.runInContext('selected', restored), state.selected)
assert.equal(vm.runInContext('mode', restored), state.mode)
restored.request('profile', 'quality')
assert.equal(messages.at(-1).path, 'quality')
restored.receive({profile:'quality',finished:true})
assert.equal(elements['#profile'].value,'quality')
restored.play(0)
assert.equal(messages.at(-1).state.query, state.query)
assert.match(ui.image({picture:12,resume:27}), /http:\/\/moonlit\.localhost\/27"/)
assert.match(desktop.image({picture:12}), /moonlit:\/\/localhost\/12"/)
assert.equal(ui.image({picture:null}), '')
