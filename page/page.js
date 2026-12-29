// The page: it draws the flash, plays each run step by step, and lets the visitor cut the power.

import { ASK, BOOT, CONFIRM, Device, IMAGES, POWER_CUT, TRIAL } from "./device.js";

const $ = (id) => document.getElementById(id);
const choose = (name, value) => (document.querySelector(`input[name="${name}"][value="${value}"]`).checked = true);
const chosen = (name) => Number(document.querySelector(`input[name="${name}"]:checked`).value);
const newSeed = () => Math.floor(Math.random() * 2 ** 32);

let device = null;
/** The run on the screen, or null, and the step that it shows. */
let run = null;
let at = 0;
/** The moves that the page plays by itself, or null while the visitor plays. */
let show = null;
/** An image is lost, or random cuts have done harm. Only a new device can follow. */
let isOver = false;

// ---------------------------------------------------------------- One thing after the other

let [next, timer, isPaused] = [null, 0, false];

/** Does this in a moment, or when the visitor lets the page go on. */
function later(job, delay) {
  clearTimeout(timer);
  next = job;
  if (!isPaused) timer = setTimeout(job, delay);
}

function pause() {
  clearTimeout(timer);
  isPaused = true;
  buttons();
}

function goOn() {
  isPaused = false;
  buttons();
  next();
}

// ---------------------------------------------------------------- The state of the page

function start() {
  clearTimeout(timer);
  [run, show, isPaused] = [null, null, false];
  const say = device.start(chosen("layout"), chosen("contract"));
  $("log").replaceChildren();
  $("file").open = false;
  $("challenge").textContent = device.challenge();
  $("verdict").textContent = device.verdict();
  $("numbers").textContent = device.numbers();
  $("show").hidden = device.isProved;
  $("damage").hidden = device.contract === 3;
  $("confirm").hidden = device.layout !== TRIAL;
  $("under-c2").hidden = device.contract !== 2 || device.isProved;
  $("under-c3").hidden = device.contract !== 3;
  build();
  draw(device.picture(0));
  tell({ log: [], say });
  $("spoken").textContent = `${device.verdict()} ${say}`;
  buttons();
}

/** Writes down what has happened, and says the last of it. */
function tell({ log, say, isBad, ...rest }) {
  for (const { text, kind } of log) {
    const item = document.createElement("li");
    item.textContent = text;
    item.className = kind ?? "";
    $("log").append(item);
  }
  tellStatus(say);
  $("status").classList.toggle("bad", isBad ?? false);
  const file = device.file();
  $("text").textContent = file;
  $("save").href = `data:text/plain;charset=utf-8,${encodeURIComponent(file)}`;
  $("file").hidden = file === "";
  isOver = rest.isOver ?? false;
}

/** The same for the eye and for a screen reader, which hears only this and not each step. */
function tellStatus(words) {
  $("status").textContent = $("spoken").textContent = words;
}

function buttons() {
  const last = document.activeElement;
  const isIdle = run === null && show === null && !isOver;
  document.body.dataset.power = device.isOn ? "on" : "off";
  $("cut").disabled = run === null || show !== null;
  $("pause").disabled = run === null && show === null;
  $("pause").textContent = isPaused ? "Go on" : "Pause";
  $("ask").disabled = !isIdle || !device.mayAsk || device.isOnTrial;
  $("confirm").disabled = !isIdle || !device.mayAsk || !device.isOnTrial;
  $("write").disabled = !isIdle || !device.mayWrite;
  $("boot").disabled = !isIdle;
  $("boot").textContent = device.isOn ? "Restart" : "Switch on";
  $("track").classList.toggle("is-hidden", run === null);
  // Somebody who uses the keyboard goes on with the button that comes next.
  if (last?.disabled || (last === $("track") && run === null)) [$("cut"), $("ask"), $("confirm"), $("boot"), $("reset")].find((button) => !button.disabled).focus({ preventScroll: true });
}

// ---------------------------------------------------------------- Drawing

let cells = [];

/** One row for each sector. Units that the layout does not use are left out. */
function build() {
  const { flash } = device.picture(0);
  cells = flash.map((units) => units.map(() => document.createElement("div")));
  const rows = cells.map((row, sector) => {
    const [line, label] = [document.createElement("div"), document.createElement("span")];
    line.className = "sector";
    label.textContent = device.nameOf(sector);
    line.append(label, ...row);
    return line;
  });
  $("flash").replaceChildren(...rows);
}

function draw({ step, flash }) {
  cells.forEach((row, s) =>
    row.forEach((cell, u) => {
      const { look, number, wasCut, isShaky } = flash[s][u];
      const isNow = step.kind > 0 && step.sector === s && (step.kind === 1 || step.unit === u);
      const classes = { now: isNow && !step.wasCut, refused: isNow && step.isRefused, "was-cut": wasCut, shaky: isShaky };
      cell.className = ["unit", look, ...Object.keys(classes).filter((name) => classes[name])].join(" ");
      const isImage = IMAGES.includes(look);
      cell.textContent = isShaky ? "~" : look === "garbage" ? "?" : isImage ? `v${number}` : look === "number" ? number : look;
    }),
  );
  $("flash").setAttribute("aria-label", device.inWords(flash));
}

// ---------------------------------------------------------------- Runs

/** The application writes a new image to slot B. */
function write() {
  const done = device.writeNewImage();
  if (!show) done.say += " Ask for a swap.";
  tell(done);
  draw(device.picture(0));
}

function play(theRun) {
  run = theRun;
  $("track").max = Math.max(2, run.steps);
  if (run.steps === 0) finish();
  else showStep(1);
  buttons();
}

function showStep(step) {
  at = step;
  $("track").value = step;
  draw(run.pictures[step]);
  $("status").textContent = device.now(run, step);
  $("track").setAttribute("aria-valuetext", device.now(run, step));
  $("status").classList.remove("bad");
  // A boot takes about five seconds, and no step goes by too fast to be hit.
  const delay = Math.min(700, Math.max(250, 5000 / run.steps));
  later(step < run.steps ? () => showStep(step + 1) : finish, delay);
}

/** The visitor cuts the power in the step on the screen. */
function cut() {
  run = device.cut(run, at, chosen("damage"));
  finish();
}

function finish() {
  clearTimeout(timer);
  const done = device.accept(run);
  const { step, flash } = run.pictures.at(-1);
  run = null;
  draw({ step: device.isOn ? {} : step, flash });
  tell(done);
  if (show) playNext();
  else isPaused = false;
  buttons();
}

// ---------------------------------------------------------------- The page plays by itself

/** Plays a shortest way to lose an image. */
function showShortest() {
  start();
  show = { at: 0 };
  tellStatus("Looking for a shortest way to lose an image.");
  buttons();
  // The button for this stands far below the flash.
  $("device").scrollIntoView();
  $("pause").focus({ preventScroll: true });
  // The search can take a second or two, so the page is drawn first.
  later(() => {
    show.length = device.rust.find_shortest();
    playNext();
  }, 50);
}

/** Waits, so that the visitor can read what has happened, and plays the next move. */
function playNext() {
  const time = Math.max(2500, 40 * $("status").textContent.length);
  if (show.at === show.length) {
    [show, isPaused] = [null, false];
    return buttons();
  }
  later(() => {
    const move = device.show(show.at++);
    // The choice shows what the cut leaves, so that a visitor can do the same. Under C3 there is none.
    if (move?.end === POWER_CUT && device.contract !== 3) choose("damage", device.damageOf(move));
    if (move) return play(move);
    write();
    playNext();
  }, show.at === 0 ? 500 : time);
}

function cutAtRandom() {
  start();
  const done = device.cutAtRandom(10000, newSeed());
  draw(device.picture(0));
  tell(done);
  buttons();
}

// ---------------------------------------------------------------- Start

/** The texts above the tables change with the choice, so the row that was picked is put back in its place. */
function startInPlace({ target }) {
  const { top } = target.getBoundingClientRect();
  start();
  scrollBy(0, target.getBoundingClientRect().top - top);
}

$("cut").onclick = cut;
// The run waits while the button is down, so that the cut hits the step that the visitor has seen.
$("cut").onpointerdown = () => !$("cut").disabled && pause();
$("pause").onclick = () => {
  if (isPaused) return goOn();
  pause();
  // Who hears the page is told now in which step it stands.
  $("spoken").textContent = $("status").textContent;
};
$("ask").onclick = () => play(device.begin(ASK, newSeed()));
$("confirm").onclick = () => play(device.begin(CONFIRM, newSeed()));
$("write").onclick = write;
$("boot").onclick = () => play(device.begin(BOOT, newSeed()));
$("track").onpointerdown = () => run && pause();
$("track").oninput = () => {
  if (run === null) return;
  pause();
  showStep(Math.min(Number($("track").value), run.steps));
};
$("many").onclick = cutAtRandom;
$("show").onclick = showShortest;
$("reset").onclick = start;
// A key that is held down presses a button only once. Only Enter would press it again and again.
document.addEventListener("keydown", (event) => event.repeat && event.key === "Enter" && event.target.matches?.("button") && event.preventDefault());

try {
  const bytes = await (await fetch("swap.wasm")).arrayBuffer();
  device = new Device((await WebAssembly.instantiate(bytes)).instance.exports);
  $("size").textContent = `${Math.round(bytes.byteLength / 1000)}\u00a0kB`;
  for (const button of document.querySelectorAll("button")) button.disabled = false;
  for (const input of document.querySelectorAll("#choices input")) input.onchange = startInPlace;
  start();
} catch (error) {
  tellStatus("The compiled code did not arrive, so nothing works here. Please load the page again.");
  throw error;
}
