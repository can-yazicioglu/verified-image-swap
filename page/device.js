// The device of the page: the Rust code in WebAssembly, and what can be said about its runs in words.
// Nothing here knows the page itself, so `test.mjs` can play thousands of lives and check each sentence.

/** For each contract the layouts for which there is a proof. `test.mjs` compares this with the search. */
export const PROVED = { 1: [1, 2, 3, 4], 2: [2, 3, 4], 3: [] };

export const [BOOT, ASK, CONFIRM] = [0, 1, 2];
/** The ways in which a run ends. There are two more: 2, a request finds that a swap is due already, and 7, a
 * confirmation finds no trial. */
export const [NOTHING_TO_DO, SWAPPED, ASKED, POWER_CUT] = [0, 1, 3, 4];
export const [ON_TRIAL, WENT_BACK, CONFIRMED] = [5, 6, 8];
const NEW_IMAGE = 9;
const [WRONG_ORDER, LOST] = [1, 2];
const GARBAGE = 2;

const DATA = ["slot A", "slot B", "scratch"];
const MARKS = {
  1: ["marks", "flag"],
  2: ["record 0", "record 1", "record 2"],
  3: ["log 0", "log 1", "pointer"],
  4: ["log 0", "log 1", "pointer"],
};
export const TRIAL = 4;
export const LAYOUTS = { 1: "L1", 2: "L2", 3: "L3", [TRIAL]: "Trial" };
const LOOKS = ["", "blue", "orange", "stale", "number", "set", "garbage"];
export const IMAGES = ["blue", "orange", "stale"];

const count = (number, noun) => `${number.toLocaleString("en-GB")} ${noun}${number === 1 ? "" : "s"}`;
const listed = (words) => words.join(", ").replace(/, ([^,]*)$/, " and $1");
const capital = (words) => words[0].toUpperCase() + words.slice(1);
const named = (versions) => `${versions.length === 1 ? "Version" : "Versions"} ${listed(versions)}`;

/** The version of the image in a slot or in the scratch sector, or null if it is not complete there. A
 * unit that can read differently every time belongs to no image. */
const versionIn = (row) =>
  row.every((unit) => IMAGES.includes(unit.look) && !unit.isShaky && unit.number === row[0].number)
    ? row[0].number
    : null;

/** How many of the two images are in the slots, complete and not outdated. */
const imagesIn = (flash) =>
  new Set(flash.slice(0, 2).filter((slot) => versionIn(slot) !== null && slot[0].look !== "stale").map(versionIn)).size;

const inSlots = (flash) => {
  const contents = flash.slice(0, 2).map((slot) => {
    const version = versionIn(slot);
    if (version === null) return "no complete image";
    return `version ${version}${slot[0].look === "stale" ? ", which is outdated" : ""}`;
  });
  return `Slot A holds ${contents[0]}, slot B ${contents[1]}.`;
};

/** What a unit shows, for somebody who cannot see it. */
function shownBy({ look, number, wasCut, isShaky }) {
  const shows = { "": "erased", number: `number ${number}`, stale: `version ${number}, outdated` }[look];
  const content = isShaky ? "different at each read" : shows ?? (IMAGES.includes(look) ? `version ${number}` : look);
  return wasCut ? `${content} (hit by a cut)` : content;
}

export class Device {
  constructor(rust) {
    this.rust = rust;
  }

  /** A new device with this layout and this contract. It has made its first boot. */
  start(layout, contract) {
    this.rust.start(layout, contract);
    Object.assign(this, { layout, contract, boots: 1, cuts: 0, isOn: true, mayAsk: true, isOnTrial: false });
    this.isProved = PROVED[contract].includes(layout);
    this.versions = [1, 2];
    /** Whether a swap is due, as the application sees it. After a request that was cut nobody knows. */
    this.isDue = "no";
    return "The device has booted and runs version 1 of its firmware. Version 2 waits in slot B. Ask for a swap.";
  }

  /** What one can expect of this contract with this layout. */
  challenge() {
    const contract = { 1: "zero again", 2: "one attempt", 3: "unsteady reads" }[this.contract];
    const layout = {
      1: "marks and a flag",
      2: "three records in turn",
      3: "two logs and a pointer",
      [TRIAL]: "two logs, a pointer and a way back",
    }[this.layout];
    const pair = `With C${this.contract} (${contract}) and ${LAYOUTS[this.layout]} (${layout})`;
    if (this.isProved) return `${pair} no image gets lost, whatever you do. This is proved. You are welcome to try.`;
    return `${pair} one cut can lose an image. Can you find it?`;
  }

  /** The same in short. */
  verdict() {
    return `With C${this.contract} and ${LAYOUTS[this.layout]} ${this.isProved ? "no image gets lost" : "one cut can lose an image"}.`;
  }

  /** What a number in a unit of the marks means. */
  numbers() {
    return {
      1: "A mark or a flag that shows garbage counts as set.",
      2: "The number in a record says which copy is next, or 0 if nothing is due. The newest record counts (0 follows 3).",
      3: "A log begins with the number of copies that were done when it was opened. If it does not begin with a number, nothing is due. If the pointer is set, log 1 counts, and otherwise log 0. Garbage counts as set in a mark, but not in the pointer.",
      [TRIAL]: "A log begins with the number of copies that were done when it was opened. Three of them exchange the images, and three more take this back. A confirmation opens a log with 6, as if all were done. If it does not begin with a number, nothing is due. If the pointer is set, log 1 counts, and otherwise log 0. Garbage counts as set in a mark, but not in the pointer.",
    }[this.layout];
  }

  // ------------------------------------------------------------------ What Rust hands over

  /** Picture `i` of the last run: the step that leads to it, and what each unit shows. */
  picture(i) {
    const { look, memory } = this.rust;
    const [address, each, sectors, units] = [0, 2, 3, 4].map(look);
    const raw = new Uint8Array(memory.buffer, address + i * each, each);
    const unitAt = (at) => ({
      look: LOOKS[raw[at]],
      number: raw[at + 1],
      wasCut: raw[at + 2] > 0,
      wasCutInErase: raw[at + 2] === 2,
      isShaky: raw[at + 3] === 1,
    });
    return {
      step: { kind: raw[0], sector: raw[1], unit: raw[2], wasCut: raw[3] % 2 === 1, isRefused: raw[3] > 1 },
      flash: Array.from({ length: sectors }, (_, s) =>
        Array.from({ length: units }, (_, u) => unitAt(4 + 4 * (s * units + u))).slice(0, look(6 + s)),
      ),
    };
  }

  /** The last run with all its pictures. The first one shows the flash before the first step. */
  taken(call, end, seed) {
    const pictures = Array.from({ length: this.rust.look(1) + 1 }, (_, i) => this.picture(i));
    return { call, end, seed, pictures, steps: pictures.length - 1 };
  }

  /** The life of the device up to the first failure as a file, or nothing. */
  file() {
    const length = this.rust.write_down();
    return new TextDecoder().decode(new Uint8Array(this.rust.memory.buffer, this.rust.text(), length));
  }

  // ------------------------------------------------------------------ Runs

  /** Tries a boot, a request or a confirmation. It counts when `accept` is called. */
  begin(call, seed) {
    if (call === BOOT) this.boots += 1;
    this.isOn = true;
    return this.taken(call, this.rust.run(call, 0, 0, seed), seed);
  }

  /** The same run, but the power fails in this step. Under C3 the unit can show anything anyhow. */
  cut({ call, seed }, step, damage) {
    return this.taken(call, this.rust.run(call, step, this.contract === 3 ? GARBAGE : damage, seed), seed);
  }

  /** What the cut of this run has left: looking erased, looking finished, or garbage. */
  damageOf({ pictures }) {
    const { step, flash } = pictures.at(-1);
    const units = step.kind === 1 ? flash[step.sector] : [flash[step.sector][step.unit]];
    if (units.every(({ look }) => look === "")) return 0;
    return units.some(({ look }) => look === "garbage") ? GARBAGE : 1;
  }

  /** Move number `i` of the shortest way to lose an image, or null if the application writes a new image. */
  show(i) {
    const end = this.rust.show_shortest(i);
    if (end === NEW_IMAGE) return null;
    const call = this.rust.look(5);
    if (call === BOOT) this.boots += 1;
    this.isOn = true;
    return this.taken(call, end, 0);
  }

  /** The version of an image has one byte in the pictures. */
  get mayWrite() {
    return this.mayAsk && !this.isOnTrial && Math.max(...this.versions) < 255;
  }

  /** The application writes a new image to slot B. */
  writeNewImage() {
    const version = this.rust.write_new_image();
    this.versions = [this.versions[0], version];
    return {
      log: [{ text: `The application wrote version ${version} to slot B.` }],
      say: `Version ${version} waits in slot B.`,
    };
  }

  /** This run has happened. Gives what the page writes down about it, and what it says. */
  accept(run) {
    const verdict = this.rust.accept();
    const { step, flash } = run.pictures.at(-1);
    const log = this.refused(run).map((text) => ({ text, kind: "bad" }));
    if (run.end === POWER_CUT) {
      Object.assign(this, { cuts: this.cuts + 1, isOn: false, mayAsk: false });
      if (run.call !== BOOT) this.isDue = "maybe";
      log.push({ text: `${this.whoseRun(run)} was cut in step ${run.steps}, while the code ${this.does(step, run, true)}.` });
      return { log, say: "The power is gone, and with it all that the code knew. This is what the flash still holds." };
    }
    if (run.call === CONFIRM) {
      this.mayAsk = false;
      const [version] = this.versions;
      if (run.end === CONFIRMED) {
        log.push({ text: `Version ${version} confirmed itself.`, kind: "good" });
        return { log, say: `Version ${version} stays for good. Restart the device.` };
      }
      log.push({ text: `Version ${version} confirmed itself, but the code knows of no trial.`, kind: "bad" });
      return { log, say: "The code knows of no trial, although there is one. Restart the device." };
    }
    if (run.call === ASK) {
      this.mayAsk = false;
      if (run.end === ASKED) {
        this.isDue = "yes";
        log.push({ text: "The application asked for a swap." });
        return { log, say: "A swap is due. Restart the device to carry it out." };
      }
      this.isDue = "maybe";
      log.push({ text: "The application asked, but the code takes a swap for due already, although none is.", kind: "bad" });
      return { log, say: "The code takes a swap for due already, although none is. Restart the device." };
    }
    this.mayAsk = true;
    const { found, wrong, good } = this.judge(run, verdict, flash);
    const cuts = count(this.cuts, "cut");
    if (wrong) {
      log.push({ text: `${found} ${inSlots(flash)} ${wrong}`, kind: "bad" });
      const isOver = verdict === LOST;
      return { log, say: `After ${cuts}: ${wrong}${isOver ? " Take a new device." : ""}`, isBad: true, isOver };
    }
    if (this.isOnTrial) {
      const [tried, old] = this.versions;
      log.push({ text: `${found} ${inSlots(flash)}`, kind: good });
      return { log, say: `Version ${tried} runs on trial. If it does not confirm itself, the next boot brings version ${old} back.` };
    }
    const next = this.isRestless() ? " But the next boot can start to copy, although nobody has asked again." : "";
    log.push({ text: `${found} ${inSlots(flash)}${next}`, kind: good });
    return { log, say: `${found} Both images are complete after ${cuts}.${next}` };
  }

  /** What a boot that returned has done, and what is wrong with the images. */
  judge(run, verdict, flash) {
    const [wasDue, wasOnTrial] = [this.isDue, this.isOnTrial];
    const inBoth = flash.slice(0, 2).map(versionIn);
    const did = {
      [NOTHING_TO_DO]: "found nothing to do",
      [SWAPPED]: "finished the swap",
      [ON_TRIAL]: `put ${inBoth[0] ? `version ${inBoth[0]}` : "what is in slot A"} on trial`,
      [WENT_BACK]: wasOnTrial ? "took the exchange back" : this.wayBackWithoutATrial(),
    }[run.end];
    const isDone = run.end !== NOTHING_TO_DO;
    const isUnasked = isDone && wasDue === "no" && !wasOnTrial;
    const isSwap = run.end === SWAPPED || run.end === ON_TRIAL;
    const found = `Boot ${this.boots} ${isUnasked && isSwap ? "went on with a swap, although none was due" : did}.`;
    this.isDue = "no";
    this.isOnTrial = run.end === ON_TRIAL;
    if (verdict === LOST) return { found, wrong: this.missing(inBoth, versionIn(flash[2])) };
    this.versions = inBoth;
    if (verdict !== WRONG_ORDER) return { found, good: isDone && !isUnasked ? "good" : "" };
    if (this.layout === TRIAL) return { found, wrong: "The images are in the wrong order." };
    const wrong = {
      no: "The images have changed places, although nobody has asked again.",
      yes: "The images have not changed places, although a swap was due.",
      maybe: "The images have not changed places.",
    }[wasDue];
    return { found, wrong };
  }

  /** With steady reads only a cut right after the exchange can lead here. Without them a log can also read as if
   * there had been an exchange. */
  wayBackWithoutATrial() {
    if (this.contract === 3) return "made the way back, although no image was running on trial";
    return "took the exchange back, since a cut has used the trial up";
  }

  /** Which images are not in the slots any more. */
  missing(found, inScratch) {
    const gone = this.versions.filter((version) => !found.includes(version));
    const lost = gone.filter((version) => version !== inScratch);
    const isAre = lost.length === 1 ? "is" : "are";
    const sentences = [
      lost.length > 0 && `${named(lost)} ${isAre} lost.`,
      gone.includes(inScratch) && `Version ${inScratch} is in neither slot, only in the scratch sector.`,
    ];
    return sentences.filter(Boolean).join(" ");
  }

  /** Whether a later boot can find something to do although nobody asks. Under C3 each one can read
   * something else, so this tries many. None of them counts. */
  isRestless() {
    const seeds = Array.from({ length: this.contract === 3 ? 1000 : 1 }, (_, seed) => seed);
    return seeds.some((seed) => this.rust.run(BOOT, 0, 0, seed) !== NOTHING_TO_DO);
  }

  /** Cuts the power of a new device this often, at random. If this does harm, the page shows that device. */
  cutAtRandom(cuts, seed) {
    const harm = this.rust.cut_at_random(cuts, seed);
    if (harm === 0) {
      const text = `Another device took ${count(cuts, "random cut")}, and after each boot that got through both images were where they belong.`;
      return { log: [{ text, kind: "good" }], say: `${text} The one below is new.` };
    }
    const { flash } = this.picture(0);
    const what = [
      "neither of the two images was in a slot",
      "one of the two images was in neither slot",
      "the images were in the wrong order",
    ][imagesIn(flash)];
    const text = `After ${count(harm, "random cut")} ${what}. ${inSlots(flash)}`;
    return { log: [{ text, kind: "bad" }], say: `${text} Take a new device.`, isBad: true, isOver: true };
  }

  // ------------------------------------------------------------------ Words

  nameOf(sector) {
    return [...DATA, ...MARKS[this.layout]][sector];
  }

  nameOfUnit({ sector, unit }) {
    const name = this.nameOf(sector);
    if (name === "marks") return `mark ${unit + 1}`;
    if (name === "flag" || name === "pointer") return `the ${name}`;
    if (name.startsWith("record")) return name;
    if (name.startsWith("log")) return unit === 0 ? `the start of ${name}` : `mark ${unit} of ${name}`;
    return `unit ${unit + 1} of ${name === "scratch" ? "the scratch sector" : name}`;
  }

  /** What the code does in a step, for the present and for the past. */
  does(step, run, isPast = false) {
    const [erases, writes, sets] = isPast ? ["erased", "wrote", "set"] : ["erases", "writes", "sets"];
    if (step.kind === 1) {
      const name = this.nameOf(step.sector);
      const the = name === "scratch" ? "the scratch sector" : /^(slot|log|record)/.test(name) ? name : `the ${name}`;
      return `${erases} ${the}`;
    }
    const unit = this.nameOfUnit(step);
    const { wasCut, wasCutInErase } = this.before(step, run);
    const isAgain = (step.isRefused || wasCut) && !wasCutInErase;
    return `${/^(mark|the flag|the pointer)/.test(unit) ? sets : writes} ${unit}${isAgain ? " again" : ""}`;
  }

  /** The unit on which this step works, as it was before. */
  before(step, run) {
    const picture = run.pictures[run.pictures.findIndex((picture) => picture.step === step) - 1];
    return picture.flash[step.sector][step.unit];
  }

  /** Why the contract does not allow this step. */
  reason(step, run) {
    return this.before(step, run).wasCutInErase ? "although the last erase was cut" : "although this flash allows one attempt only";
  }

  whoseRun(run) {
    return { [ASK]: "The request", [CONFIRM]: "The confirmation" }[run.call] ?? `Boot ${this.boots}`;
  }

  /** The step on the screen. The page plays some runs only up to a cut, and then the number of all steps is
   * not known. */
  now(run, at) {
    const { step } = run.pictures[at];
    const others = { [ASK]: "The application asks for a swap", [CONFIRM]: `Version ${this.versions[0]} confirms itself` };
    const who = others[run.call] ?? `Boot ${this.boots}`;
    const ofAll = run.end === POWER_CUT ? "" : ` of ${run.steps}`;
    const refused = step.isRefused ? `, ${this.reason(step, run)}` : "";
    return `${who}, step ${at}${ofAll}. The code ${this.does(step, run)}${refused}.`;
  }

  /** The steps that the contract does not allow and that no cut has hit, and what has come of them. */
  refused(run) {
    const steps = run.pictures.filter(({ step }) => step.isRefused && !step.wasCut).map(({ step }) => step);
    const last = run.pictures.at(-1).flash;
    return steps.map((step) => {
      const name = capital(this.nameOfUnit(step));
      const { wasCut, isShaky, look } = last[step.sector][step.unit];
      const effects = {
        shaky: ` ${name} can ${wasCut ? "still" : "now"} read differently each time.`,
        ignored: ` ${name} still reads as erased, and the flash does not say so.`,
      };
      const effect = isShaky ? effects.shaky : wasCut && look === "" ? effects.ignored : "";
      return `${this.whoseRun(run)} ${this.does(step, run, true)}, ${this.reason(step, run)}.${effect}`;
    });
  }

  /** The whole flash in words. Units of a sector that show the same are told together. */
  inWords(flash) {
    const rows = flash.map((row, sector) => {
      const groups = [];
      for (const unit of row.map(shownBy)) {
        if (groups.at(-1)?.[0] === unit) groups.at(-1)[1] += 1;
        else groups.push([unit, 1]);
      }
      const words = groups.map(([unit, times]) => (times === 1 || groups.length === 1 ? unit : `${times} times ${unit}`));
      return `${capital(this.nameOf(sector))}: ${words.join(", ")}.`;
    });
    return rows.join(" ");
  }
}
