// Runs the files that the page loads, without a browser:
//
//     node page/test.mjs target/page/swap.wasm
//
// For the pairs with a proof 10,000 random cuts must do no harm and there must be no way to lose an
// image. For all others there must be both, and the way that the page shows must lose one. Then random
// visitors play on each pair, and what the page says has to fit what the flash shows. In the end somebody
// presses every button of the page itself.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  ASK,
  ASKED,
  BOOT,
  CONFIRM,
  Device,
  IMAGES,
  LAYOUTS,
  NOTHING_TO_DO,
  ON_TRIAL,
  PROVED,
  SWAPPED,
  TRIAL,
} from "./device.js";

const compiled = readFileSync(process.argv[2]);
const { instance } = await WebAssembly.instantiate(compiled);
const rust = instance.exports;
const device = new Device(rust);

/** Numbers that look random, and are the same each time. */
let state = 1;
const below = (limit) => {
  state = (Math.imul(state, 1103515245) + 12345) >>> 0;
  return (state >>> 16) % limit;
};

/** Whether a row shows this version in all its units, and at every read. */
const holds = (row, version) =>
  row.every(({ look, number, isShaky }) => IMAGES.includes(look) && number === version && !isShaky);

/** What the page has written down and said, compared with the flash that it shows. */
function check({ log, say }, flash, where) {
  const said = [...log.map(({ text }) => text), say].join(" ");
  assert.doesNotMatch(said, /undefined|null|NaN|  | \.|Versions?\s+(is|are)/, where);
  const [a, b, scratch] = flash;
  for (const [, slot, version] of said.matchAll(/slot (A|B) (?:holds )?version (\d+)/gi)) {
    assert.ok(holds(slot === "A" ? a : b, Number(version)), `${where}: ${said}`);
  }
  for (const [, versions] of said.matchAll(/Versions? ([\d and]+) (?:is|are) lost/g)) {
    for (const version of versions.split(" and ").map(Number)) {
      assert.ok(![a, b, scratch].some((row) => holds(row, version)), `${where}: ${said}`);
    }
  }
  // A version is outdated or not, wherever it stands.
  const [outdated, others] = [["stale"], ["blue", "orange"]].map((looks) => [a, b, scratch].flat().filter(({ look }) => looks.includes(look)));
  for (const { number } of outdated) assert.ok(!others.some((unit) => unit.number === number), `${where}: ${said}`);
  const inSlot = [a, b].filter((slot) => holds(slot, slot[0].number) && slot[0].look !== "stale").map(([unit]) => unit.number);
  const stories = [/neither of the two images was in a slot/, /one of the two images was in neither slot/, /the images were in the wrong order/];
  stories.forEach((story, images) => story.test(said) && assert.equal(new Set(inSlot).size, images, `${where}: ${said}`));
  for (const [, version] of said.matchAll(/Version (\d+) is in neither slot/g)) {
    assert.ok(holds(scratch, Number(version)) && !holds(a, Number(version)) && !holds(b, Number(version)), where);
  }
  for (const [, mark] of said.matchAll(/Mark (\d+) still reads as erased/g)) {
    assert.deepEqual(flash[3][mark - 1].look + flash[3][mark - 1].isShaky, "false", `${where}: ${said}`);
  }
  if (/Both images are complete/.test(say)) assert.ok([a, b].every((row) => holds(row, row[0].number)), where);
  return said;
}

/** The versions in the two slots. */
const inSlots = ([a, b]) => [a[0].number, b[0].number];

/** Somebody who presses whatever button there is. */
function visit(layout, contract, moves, where) {
  const heard = new Set([device.start(layout, contract), device.challenge(), device.verdict()]);
  let before = inSlots(device.picture(0).flash);
  for (let i = 0; i < moves; i++) {
    const call = device.mayAsk && below(2) === 0 ? (device.isOnTrial ? CONFIRM : ASK) : BOOT;
    let run = device.begin(call, below(1 << 16));
    if (run.steps > 0) assert.match(device.now(run, 1 + below(run.steps)), /^(Boot|The app|Version).* The code \w+ .*\.$/, where);
    if (run.steps > 0 && below(3) > 0) run = device.cut(run, 1 + below(run.steps), below(3));
    const told = device.accept(run);
    const { flash } = run.pictures.at(-1);
    const said = check(told, flash, where);
    if (device.isProved) assert.ok(!told.log.some(({ kind }) => kind === "bad"), `${where}: ${said}`);
    if (device.isProved && run.end === ASKED) {
      assert.equal(rust.run(BOOT, 0, 0, i), layout === TRIAL ? ON_TRIAL : SWAPPED, `${where}: ${said}`);
    }
    if (/But the next boot can/.test(told.say)) assert.ok(!device.isProved, `${where}: ${said}`);
    // With unsteady reads nobody can tell whether there has been an exchange.
    if (/used the trial up/.test(said)) assert.ok(contract < 3, `${where}: ${said}`);
    if (/images have changed places/.test(said)) assert.deepEqual(inSlots(flash), [...before].reverse(), `${where}: ${said}`);
    if (/images have not changed places/.test(said)) assert.deepEqual(inSlots(flash), before, `${where}: ${said}`);
    told.log.forEach(({ text }) => heard.add(text));
    heard.add(told.say);
    if (told.isOver) break;
    if (!device.mayAsk) continue;
    before = inSlots(flash);
    if (device.mayWrite && below(3) === 0) {
      const written = device.writeNewImage();
      before = inSlots(device.picture(0).flash);
      check(written, device.picture(0).flash, where);
    }
  }
  return heard;
}

for (const contract of [1, 2, 3]) {
  for (const layout of [1, 2, 3, TRIAL]) {
    const pair = `${LAYOUTS[layout]} under C${contract}`;
    device.start(layout, contract);
    const moves = rust.find_shortest();
    assert.equal(moves === 0, device.isProved, pair);
    let last = "";
    for (let i = 0; i < moves; i++) {
      const run = device.show(i);
      last = run ? check(device.accept(run), run.pictures.at(-1).flash, pair) : device.writeNewImage().say;
    }
    if (moves > 0) assert.match(last, /lost|in neither slot/, pair);
    assert.equal(device.file().includes(`layout ${LAYOUTS[layout]}\ncontract C${contract}\n`), !device.isProved, pair);

    for (let i = 0; i < 200; i++) visit(layout, contract, 25, pair);

    // Under C3 a boot can find nothing to do after a request that was cut, and the next one a swap.
    if (contract === 3) {
      device.start(layout, contract);
      const asked = device.begin(ASK, 0);
      device.accept(device.cut(asked, asked.steps, 0));
      let [run, seed] = [device.begin(BOOT, 0), 0];
      while (run.end !== NOTHING_TO_DO) run = device.begin(BOOT, ++seed);
      assert.match(device.accept(run).say, /But the next boot can start to copy/, pair);
    }

    device.start(layout, contract);
    const { log, isOver } = device.cutAtRandom(10000, 1);
    assert.equal(isOver ?? false, !device.isProved, pair);
    assert.equal(device.file() === "", device.isProved, pair);
    console.log(`${pair}: ${log[0].text}`);

    // What the page says about the flash after such harm is right as well.
    for (let seed = 2; !device.isProved && seed < 200; seed++) {
      device.start(layout, contract);
      const said = check(device.cutAtRandom(10000, seed), device.picture(0).flash, pair);
      assert.equal(/the wrong order/.test(said), device.file().includes("wrong-order"), `${pair}: ${said}`);
    }
  }
}

// ---------------------------------------------------------------- The page itself

/** As much of a browser as `page.js` needs. It knows the elements of `index.html` that have a name. */
class Element {
  constructor(attributes = "") {
    const value = (name) => new RegExp(`${name}="([^"]*)"`).exec(attributes)?.[1];
    Object.assign(this, { name: value("name"), value: value("value"), checked: / checked/.test(attributes) });
    Object.assign(this, { textContent: "", children: [], classes: new Set(), dataset: {}, disabled: / disabled/.test(attributes) });
    this.classList = {
      toggle: (name, isOn) => this.classes[isOn ? "add" : "delete"](name),
      remove: (name) => this.classes.delete(name),
    };
  }
  append(...children) {
    this.children.push(...children);
  }
  replaceChildren(...children) {
    this.children = children;
  }
  setAttribute(name, value) {
    this[name] = value;
  }
  focus() {
    document.activeElement = this;
  }
  scrollIntoView() {
    inSight = this;
  }
  /** Everything stands below the headline, and moves down when that gets longer. */
  getBoundingClientRect() {
    return { top: byName.challenge.textContent.length - scrolled };
  }
}
let inSight = null;
let scrolled = 0;
globalThis.scrollBy = (_, down) => (scrolled += down);
const listeners = {};

const html = readFileSync(new URL("index.html", import.meta.url), "utf8");
const tags = [...html.matchAll(/<(\w+)([^>]*)>/g)].map(([, tag, attributes]) => [tag, /id="([\w-]+)"/.exec(attributes)?.[1], new Element(attributes)]);
const byName = Object.fromEntries(tags.filter(([, id]) => id).map(([, id, element]) => [id, element]));
const [buttons, inputs] = ["button", "input"].map((wanted) => tags.filter(([tag]) => tag === wanted).map(([, , element]) => element));
globalThis.document = {
  body: new Element(),
  activeElement: null,
  addEventListener: (event, listener) => (listeners[event] = listener),
  createElement: () => new Element(),
  getElementById: (id) => byName[id],
  querySelector: (path) =>
    inputs.find(({ name, value, checked }) => path === `input[name="${name}"][value="${value}"]` || (checked && path === `input[name="${name}"]:checked`)),
  querySelectorAll: (path) => (path === "button" ? buttons : inputs.filter(({ name }) => ["contract", "layout"].includes(name))),
};
globalThis.fetch = async () => ({ arrayBuffer: async () => new Uint8Array(compiled).buffer });
// Time passes only when this test says so. The page never waits for two things at once.
let waiting = null;
globalThis.setTimeout = (job) => (waiting = job);
globalThis.clearTimeout = () => (waiting = null);
function passTime(check = () => {}) {
  while (waiting) {
    const job = waiting;
    waiting = null;
    job();
    check();
  }
}

await import("./page.js");

/** Presses a button, if this is possible now. */
function press(id) {
  const button = byName[id];
  if (button.disabled || button.hidden) return false;
  button.focus();
  button.onclick();
  assert.ok(!document.activeElement.disabled, `after ${id} the keyboard is on a button that is off`);
  return true;
}

function choose(name, value) {
  for (const input of inputs.filter((input) => input.name === name)) input.checked = Number(input.value) === value;
  if (name === "damage") return;
  const target = inputs.find((input) => input.checked && input.name === name);
  const { top } = target.getBoundingClientRect();
  target.onchange({ target });
  assert.equal(target.getBoundingClientRect().top, top, `the choice ${name} ${value} moves the row that was picked`);
}

/** Whether the page stops this key while it is held down on a button. The others move the page or the focus. */
function stops(key) {
  let isStopped = false;
  listeners.keydown({ key, repeat: true, target: { matches: () => true }, preventDefault: () => (isStopped = true) });
  return isStopped;
}
assert.deepEqual(["Enter", "ArrowDown", "Tab"].map(stops), [true, false, false]);

const lines = () => byName.log.children.map(({ textContent }) => textContent);
const areOff = (...ids) => ids.every((id) => byName[id].disabled);

/** Cuts the power in this step of a run that is on the screen. The page has to do that and no other thing. */
function cutIn(step, damage, where) {
  byName.track.onpointerdown();
  assert.equal(waiting, null, where);
  byName.track.value = String(step);
  byName.track.oninput();
  assert.equal(waiting, null, where);
  const [, shown, steps, done] = /step (\d+) of (\d+)\. The code (.*)\.$/.exec(byName.status.textContent);
  assert.equal(Number(shown), Math.min(step, Number(steps)), where);
  choose("damage", damage);
  assert.ok(press("cut"), where);
  const last = lines().at(-1);
  assert.match(last, new RegExp(`was cut in step ${shown}, while the code `), where);
  // "sets mark 2" on the screen is "set mark 2" in the list.
  assert.equal(last.split("while the code ")[1].split(" ").slice(1).join(" "), `${done.split(", although")[0].split(" ").slice(1).join(" ")}.`, where);
  const hit = byName.flash.children.flatMap(({ children }) => children.slice(1)).filter(({ className }) => /was-cut/.test(className));
  assert.ok(hit.length > 0, where);
  if (damage === 2) assert.ok(hit.some(({ className }) => /garbage|shaky/.test(className)) || /erase/.test(last), where);
  if (damage === 0) assert.ok(hit.some(({ textContent }) => /^~?$/.test(textContent)), where);
}

for (const contract of [1, 2, 3]) {
  for (const layout of [1, 2, 3, TRIAL]) {
    const where = `the page with ${LAYOUTS[layout]} under C${contract}`;
    const isProved = PROVED[contract].includes(layout);
    choose("contract", contract);
    choose("layout", layout);
    assert.match(byName.challenge.textContent, isProved ? /This is proved/ : /Can you find it/, where);
    for (const { textContent } of [byName.challenge, byName.verdict]) {
      for (const name of [`C${contract}`, LAYOUTS[layout]]) assert.ok(textContent.split(" ").includes(name), `${where}: ${textContent}`);
    }
    assert.equal(byName["under-c2"].hidden, contract !== 2 || isProved, where);
    assert.equal(byName["under-c3"].hidden, contract !== 3, where);
    let [boots, cuts] = [1, 0];
    for (let i = 0; i < 300; i++) {
      const possible = ["ask", "write", "confirm", "boot", "cut", "pause", "reset"].filter((id) => !byName[id].disabled);
      const id = possible[below(possible.length)];
      const before = lines().length;
      if (id === "cut") cutIn(1 + below(Number(byName.track.max)), below(3), where);
      else press(id);
      if (id === "pause" && waiting === null) assert.equal(byName.spoken.textContent, byName.status.textContent, where);
      if (id === "reset") [boots, cuts] = [1, 0];
      boots += Number(id === "boot");
      cuts += Number(id === "cut");
      assert.equal(document.body.dataset.power, id === "cut" ? "off" : "on", where);
      assert.ok(areOff("cut") || areOff("ask", "write", "confirm", "boot"), where);
      if (byName.pause.textContent === "Go on") assert.equal(waiting, null, where);
      if (below(2) === 0) passTime();
      // Somebody may still hold the slider when a run ends.
      if (areOff("cut")) byName.track.oninput();
      if (areOff("pause")) assert.equal(byName.pause.textContent, "Pause", where);
      const said = byName.status.textContent;
      const news = lines().slice(id === "reset" ? 0 : before);
      for (const [, number] of [...news, said].join(" ").matchAll(/Boot (\d+)/g)) assert.equal(Number(number), boots, where);
      for (const [, number] of said.matchAll(/after (\d+) cut/gi)) assert.equal(Number(number), cuts, where);
      for (const text of [...lines(), said, byName.spoken.textContent, byName.flash["aria-label"]]) {
        assert.doesNotMatch(text, /undefined|null|NaN|^$/, where);
      }
    }
    assert.ok(press("many"), where);
    assert.match(lines().at(-1), isProved ? /images were where they belong/ : /in neither slot|in a slot|wrong order/, where);
    assert.equal(byName.file.hidden, isProved, where);
    assert.equal(areOff("ask", "write", "confirm", "boot"), !isProved, where);
    choose("damage", 2);
    assert.equal(press("show"), !isProved, where);
    if (!isProved) assert.equal(inSight, byName.device, where);
    inSight = null;
    passTime(() => assert.ok(areOff("ask", "write", "confirm", "boot", "cut"), where));
    assert.match(lines().at(-1), isProved ? /images were where they belong/ : /lost|in neither slot/, where);
    // The only cut in this way under C2 leaves a mark looking erased, and the page chooses that.
    if (contract === 2 && !isProved) assert.equal(document.querySelector('input[name="damage"]:checked').value, "0", where);
  }
}

// A cut in the copy of an image that was replaced can leave garbage as well.
choose("contract", 2);
choose("layout", 1);
for (const [id, step, damage] of [["ask"], ["boot", 18, 0], ["boot"], ["write"], ["boot", 3, 2]]) {
  press(id);
  if (step) cutIn(step, damage, "an outdated image");
  else passTime();
}
console.log("The buttons of the page do what they say.");
