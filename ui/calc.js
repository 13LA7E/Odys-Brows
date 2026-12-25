// Sums, units and currencies typed in the address bar (Q-53). Everything is worked out here, on this
// computer: what you type is not sent anywhere. Only a table of exchange rates comes from the
// internet (rates.rs), and only when a currency is typed. Checked by tools/test_calc.js.

// ---- Sums ---------------------------------------------------------------------------------------

const FUNCTIONS = {
  sqrt: Math.sqrt, abs: Math.abs, ln: Math.log, log: Math.log10, round: Math.round,
  floor: Math.floor, ceil: Math.ceil, sin: Math.sin, cos: Math.cos, tan: Math.tan,
};
const CONSTANTS = { pi: Math.PI, 'π': Math.PI, e: Math.E };

/** "1,250.5" and "1 250,5" as a number: a comma before exactly three digits groups them. */
function number(text) {
  const t = text.replace(/,(?=\d{3}(?!\d))/g, '');
  return Number(t.replace(',', '.'));
}

function tokens(text) {
  const out = [];
  const rule = /\s*(?:(\d{1,3}(?:,\d{3})+(?:\.\d+)?|\d+(?:[.,]\d+)?(?:e[+-]?\d+)?|\.\d+)|([a-zπ]+)|(\*\*|[-+*/^()%×÷·−√!]))/iy;
  while (rule.lastIndex < text.length) {
    if (!text.slice(rule.lastIndex).trim()) break;
    const m = rule.exec(text);
    if (!m) return null;
    if (m[1]) out.push({ n: number(m[1]) });
    else if (m[2]) out.push({ w: m[2].toLowerCase() });
    else out.push({ o: { '×': '*', '·': '*', '÷': '/', '−': '-', '**': '^' }[m[3]] || m[3] });
  }
  return out;
}

/** The value of a sum, or null if it isn't one. `work` counts what was calculated. */
function calculate(text, work = { count: 0 }) {
  const list = tokens(text);
  if (!list?.length || list.length > 200) return null;
  let at = 0;
  const is = (o) => list[at]?.o === o;
  const take = (o) => is(o) && !!++at;
  const fail = () => { throw new Error('not a sum'); };
  // Each part gives [value, isPercent].
  function sum() {
    let [value, percent] = product();
    while (is('+') || is('-')) {
      const sign = list[at++].o === '+' ? 1 : -1;
      const [next, share] = product();
      work.count++;
      // "150 + 20%" is 20% of the 150.
      value += sign * (share && !percent ? value * next : next);
      percent = percent && share;
    }
    return [value, percent];
  }
  function product() {
    let [value, percent] = signed();
    for (;;) {
      const word = list[at]?.w;
      if (take('*') || (word === 'x' && ++at)) value *= signed()[0];
      else if (take('/')) value /= signed()[0];
      else if (word === 'mod' && ++at) value %= signed()[0];
      else if (word === 'of' && percent && ++at) value *= signed()[0];
      else if (is('(') || is('√') || (word && (FUNCTIONS[word] || CONSTANTS[word]))) value *= signed()[0]; // 2(3 + 4), 2 pi
      else return [value, percent];
      work.count++;
      percent = false;
    }
  }
  function signed() {
    if (take('-')) { const [v, p] = signed(); return [-v, p]; }
    if (take('+')) return signed();
    return power();
  }
  function power() {
    let [value, percent] = single();
    for (;;) {
      if (take('%')) { value /= 100; percent = true; } else if (take('!')) {
        if (!Number.isInteger(value) || value < 0 || value > 170) fail();
        let f = 1;
        for (let i = 2; i <= value; i++) f *= i;
        value = f; percent = false;
      } else break;
      work.count++;
    }
    if (take('^')) { work.count++; return [value ** signed()[0], false]; }
    return [value, percent];
  }
  function single() {
    const t = list[at++];
    if (t?.n != null) return [t.n, false];
    if (t?.o === '(') {
      const v = sum();
      if (!take(')') && at < list.length) fail(); // the last bracket may still be missing
      return v;
    }
    if (t?.o === '√') { work.count++; return [Math.sqrt(signed()[0]), false]; }
    if (t?.w && Object.hasOwn(FUNCTIONS, t.w)) {
      if (!is('(')) fail();
      work.count++;
      return [FUNCTIONS[t.w](single()[0]), false];
    }
    if (t?.w && Object.hasOwn(CONSTANTS, t.w)) return [CONSTANTS[t.w], false];
    return fail();
  }
  try {
    const [value] = sum();
    return at === list.length && Number.isFinite(value) ? value : null;
  } catch (_) { return null; }
}

/** A number to read (`grouped`) or to paste, without the noise of floating point (0.1 + 0.2). */
export function plain(value, digits = 12, grouped = false) {
  if (Number.isSafeInteger(value)) return grouped ? value.toLocaleString('en-US') : String(value);
  const v = Number(value.toPrecision(digits));
  const size = Math.abs(v);
  if (size >= 1e15 || (size < 1e-6 && size > 0)) return v.toExponential().replace('e+', 'e');
  return v.toLocaleString('en-US', { maximumSignificantDigits: digits, useGrouping: grouped });
}

// ---- Units --------------------------------------------------------------------------------------

// Kind: { name: [size in the kind's base unit, how it is written, other spellings...] }
const UNITS = {
  length: {
    mm: [0.001, 'millimetre', 'millimeter'], cm: [0.01, 'centimetre', 'centimeter'], m: [1, 'metre', 'meter'],
    km: [1000, 'kilometre', 'kilometer', 'kms'], 'µm': [1e-6, 'um', 'micron', 'micrometre', 'micrometer'], nm: [1e-9, 'nanometre', 'nanometer'],
    in: [0.0254, 'inch', 'inches', '"', '″'], ft: [0.3048, 'foot', 'feet', "'", '′'], yd: [0.9144, 'yard'], mi: [1609.344, 'mile'],
    'nautical mi': [1852, 'nmi', 'nautical mile'], 'light years': [9.4607304725808e15, 'ly', 'light year', 'lightyear'],
  },
  weight: {
    mg: [1e-6, 'milligram', 'milligramme'], g: [0.001, 'gram', 'gramme', 'gr'], kg: [1, 'kilo', 'kilogram', 'kilogramme', 'kgs'],
    t: [1000, 'tonne', 'metric ton'], oz: [0.028349523125, 'ounce'], lb: [0.45359237, 'lbs', 'pound'],
    st: [6.35029318, 'stone'], 'US tons': [907.18474, 'ton', 'us ton', 'short ton'], ct: [0.0002, 'carat'],
  },
  area: {
    'mm²': [1e-6, 'mm2', 'sq mm'], 'cm²': [1e-4, 'cm2', 'sq cm'], 'm²': [1, 'm2', 'sqm', 'sq m', 'square metre', 'square meter'], ha: [1e4, 'hectare'],
    'km²': [1e6, 'km2', 'sq km', 'square kilometre', 'square kilometer'], 'in²': [0.00064516, 'in2', 'sq in', 'square inch', 'square inches'],
    'ft²': [0.09290304, 'ft2', 'sqft', 'sq ft', 'square foot', 'square feet'], 'yd²': [0.83612736, 'yd2', 'sq yd', 'square yard'],
    acres: [4046.8564224, 'acre', 'ac'], 'mi²': [2589988.110336, 'mi2', 'sq mi', 'square mile'],
  },
  volume: {
    ml: [0.001, 'millilitre', 'milliliter', 'cc', 'cm3', 'cm³'], cl: [0.01, 'centilitre', 'centiliter'], l: [1, 'litre', 'liter', 'ltr'], 'm³': [1000, 'm3', 'cubic metre', 'cubic meter'],
    tsp: [0.00492892159375, 'teaspoon'], tbsp: [0.01478676478125, 'tablespoon'], 'fl oz': [0.0295735295625, 'floz', 'fluid ounce'], cups: [0.2365882365, 'cup'],
    'US pints': [0.473176473, 'pint', 'pt', 'us pint'], quarts: [0.946352946, 'quart', 'qt'], 'US gal': [3.785411784, 'gal', 'gallon', 'us gallon'],
    'UK pints': [0.56826125, 'uk pint', 'imperial pint'], 'UK gal': [4.54609, 'uk gallon', 'imperial gallon'], 'ft³': [28.316846592, 'ft3', 'cubic foot', 'cubic feet'],
  },
  speed: {
    'km/h': [1 / 3.6, 'kmh', 'kph', 'kmph'], mph: [0.44704, 'mi/h', 'miles per hour'], 'm/s': [1, 'mps', 'meters per second', 'metres per second'],
    knots: [1852 / 3600, 'kn', 'kt', 'knot'], 'ft/s': [0.3048, 'fps', 'feet per second'],
  },
  time: {
    ms: [0.001, 'millisecond'], s: [1, 'sec', 'second'], min: [60, 'minute'], h: [3600, 'hr', 'hour'], days: [86400, 'day', 'd'],
    weeks: [604800, 'week', 'wk'], months: [2629746, 'month'], years: [31556952, 'year', 'yr'],
  },
  data: {
    bits: [0.125, 'bit'], bytes: [1, 'byte', 'b'], kB: [1e3, 'kb', 'kilobyte'], MB: [1e6, 'mb', 'megabyte'], GB: [1e9, 'gb', 'gigabyte'], TB: [1e12, 'tb', 'terabyte'],
    PB: [1e15, 'pb', 'petabyte'], KiB: [1024, 'kib', 'kibibyte'], MiB: [1048576, 'mib', 'mebibyte'], GiB: [1073741824, 'gib', 'gibibyte'], TiB: [1099511627776, 'tib', 'tebibyte'],
    kbit: [125, 'kilobit'], Mbit: [125e3, 'mbit', 'megabit'], Gbit: [125e6, 'gbit', 'gigabit'],
  },
  'data speed': {
    'kbit/s': [125, 'kbps'], 'Mbit/s': [125e3, 'mbps'], 'Gbit/s': [125e6, 'gbps'], 'kB/s': [1e3, 'kb/s'], 'MB/s': [1e6, 'mb/s'], 'GB/s': [1e9, 'gb/s'],
  },
  energy: {
    J: [1, 'joule'], kJ: [1e3, 'kilojoule'], cal: [4.184, 'calorie'], kcal: [4184, 'kilocalorie'], Wh: [3600, 'watt hour'], kWh: [3.6e6, 'kilowatt hour'], BTU: [1055.05585262, 'btu'],
  },
  power: { W: [1, 'watt'], kW: [1e3, 'kilowatt'], MW: [1e6, 'megawatt'], hp: [745.6998715822702, 'horsepower', 'bhp'], PS: [735.49875, 'metric horsepower'] },
  pressure: { Pa: [1, 'pascal'], hPa: [100, 'mbar', 'millibar'], kPa: [1e3, 'kilopascal'], bar: [1e5], psi: [6894.757293168361], atm: [101325, 'atmosphere'], mmHg: [133.322387415, 'mmhg', 'torr'] },
  angle: { '°': [Math.PI / 180, 'deg', 'degree'], rad: [1, 'radian'], turns: [2 * Math.PI, 'turn', 'revolution'] },
  // To kelvin: [size, spelling...] and where zero is.
  temperature: { '°C': [1, 'c', 'celsius', 'degc', 'degrees c', 'degrees celsius'], '°F': [5 / 9, 'f', 'fahrenheit', 'degf', 'degrees f', 'degrees fahrenheit'], K: [1, 'k', 'kelvin'] },
  // To litres per 100 km; the "per litre" ones are the other way up.
  'fuel use': { 'l/100km': [1, 'l/100 km', 'litres per 100 km', 'liters per 100 km'], mpg: [235.214583, 'us mpg', 'miles per gallon'], 'UK mpg': [282.480936, 'imperial mpg'], 'km/l': [100, 'kpl', 'km per litre', 'km per liter'] },
};
const ZERO = { '°C': 273.15, '°F': 459.67 * 5 / 9, K: 0 };

// "metres" finds "metre", but the short names stay as they are ("ms" is not "m").
const byName = new Map();
for (const [kind, units] of Object.entries(UNITS)) {
  for (const [name, [size, ...others]] of Object.entries(units)) {
    const unit = { kind, name, size };
    const add = (k) => { if (!byName.has(k)) byName.set(k, unit); };
    for (const k of [name, ...others]) {
      add(k); add(k.toLowerCase());
      if (/[a-z]{4}$/i.test(k) && !k.endsWith('s')) add(`${k.toLowerCase()}s`);
    }
  }
}
function unitOf(text) {
  const t = text.trim().replace(/\.$/, '').replace(/\s+/g, ' ');
  return byName.get(t) || byName.get(t.toLowerCase()) || null;
}
/** Between units of one kind. */
function convert(value, from, to) {
  if (from.kind === 'temperature') return (value * from.size + ZERO[from.name]) / to.size - ZERO[to.name] / to.size;
  if (from.kind === 'fuel use') {
    const per100 = from.name === 'l/100km' ? value : from.size / value;
    return to.name === 'l/100km' ? per100 : to.size / per100;
  }
  return value * from.size / to.size;
}

// ---- Currencies ---------------------------------------------------------------------------------

const CURRENCY_WORDS = {
  USD: 'dollar us-dollar $ us$ buck', EUR: 'euro €', GBP: 'pound british-pound pound-sterling sterling quid £', JPY: 'yen ¥', INR: 'rupee indian-rupee rs ₹',
  AED: 'dirham dhs dh emirati-dirham uae-dirham د.إ', SAR: 'riyal saudi-riyal', PKR: 'pakistani-rupee', CNY: 'yuan rmb renminbi', CHF: 'franc swiss-franc', CAD: 'canadian-dollar c$ ca$',
  AUD: 'australian-dollar a$ au$', NZD: 'new-zealand-dollar nz$', SGD: 'singapore-dollar s$', HKD: 'hong-kong-dollar hk$', KRW: 'won ₩', TRY: 'lira turkish-lira ₺',
  BRL: 'real reais r$', MXN: 'mexican-peso mx$', RUB: 'ruble rouble ₽', ILS: 'shekel ₪', THB: 'baht ฿', PHP: 'philippine-peso ₱', VND: 'dong ₫', NGN: 'naira ₦', PLN: 'zloty zł',
  SEK: 'swedish-krona', NOK: 'norwegian-krone', DKK: 'danish-krone', ZAR: 'rand', UAH: 'hryvnia ₴', IDR: 'rupiah', MYR: 'ringgit', KWD: 'kuwaiti-dinar', EGP: 'egyptian-pound',
  QAR: 'qatari-riyal', OMR: 'omani-rial', BHD: 'bahraini-dinar', BDT: 'taka ৳', LKR: 'sri-lankan-rupee', BTC: 'bitcoin ₿', ETH: 'ethereum ether', XAU: '',
};
const currencies = new Map();
for (const code of typeof Intl.supportedValuesOf === 'function' ? Intl.supportedValuesOf('currency') : []) currencies.set(code.toLowerCase(), code);
for (const [code, words] of Object.entries(CURRENCY_WORDS)) {
  currencies.set(code.toLowerCase(), code);
  for (const w of words.split(' ').filter(Boolean)) {
    const name = w.replaceAll('-', ' ');
    currencies.set(name, code);
    if (/[a-z]{3}$/.test(name)) currencies.set(`${name}s`, code);
  }
}
const currencyOf = (text) => currencies.get(text.trim().toLowerCase().replace(/\s+/g, ' ')) || null;

function money(value, code) {
  // Small amounts keep digits that mean something: 1 yen is 0.0058 euros.
  const small = Math.abs(value) < 1 && value !== 0;
  let digits = 2;
  try { digits = new Intl.NumberFormat('en', { style: 'currency', currency: code }).resolvedOptions().maximumFractionDigits; } catch (_) { /* not one Intl knows */ }
  const how = small ? { maximumSignificantDigits: 4 } : { minimumFractionDigits: Number.isInteger(value) ? 0 : digits, maximumFractionDigits: digits };
  return { text: `${value.toLocaleString('en-US', how)} ${code}`, copy: value.toLocaleString('en-US', { ...how, useGrouping: false }) };
}

/** The first table with both currencies: mixing two tables would mix two days' rates. */
function exchange(value, from, to, rates) {
  for (const { source, date, rates: table } of rates?.sets || []) {
    if (!(table[from] > 0 && table[to] > 0)) continue;
    const day = new Date(`${date}T12:00:00Z`);
    const when = Number.isNaN(day.getTime()) ? date : day.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
    const result = value * table[to] / table[from];
    if (Number.isFinite(result)) return { ...money(result, to), rated: true, detail: `${source}, ${when}` };
  }
  return null;
}

// ---- What was typed -----------------------------------------------------------------------------

/** "5 ft 11 in" as inches, "10km", "(2 + 3) kg", "km" (one of it): { value, what }, where `find`
    names a unit or a currency. */
function amount(text, find) {
  const t = text.trim();
  const whole = find(t);
  if (whole) return { value: 1, what: whole };
  const parts = [...t.matchAll(/(\d[\d.,]*)\s*([a-z'"′″°]+(?:\s+(?!and\b)[a-z]+)*)(?:\s+and\s+|\s*,\s*|\s*)/giy)];
  if (parts.length > 1 && parts.map((p) => p[0]).join('') === t) {
    const all = parts.map((p) => ({ value: number(p[1]), what: find(p[2]) }));
    const last = all.at(-1).what;
    if (last?.kind && last.kind !== 'temperature' && all.every((a) => a.what?.kind === last.kind && Number.isFinite(a.value))) {
      return { value: all.reduce((sum, a) => sum + convert(a.value, a.what, last), 0), what: last };
    }
  }
  // The unit is behind the number, or, for a currency, in front of it.
  for (let i = t.length - 1; i > 0; i--) {
    for (const [name, sum] of [[t.slice(i), t.slice(0, i)], [t.slice(0, i), t.slice(i)]]) {
      const what = find(name);
      if (!what || (what.kind && sum !== t.slice(0, i))) continue;
      const value = calculate(sum);
      if (value != null) return { value, what };
    }
  }
  return null;
}

/**
 * The answer to what is typed, or null: { text, copy, detail }. `rates` is the last `rates` message
 * from the shell; { needs: 'rates' } asks for one, and { problem } says why there is none.
 */
export function answerFor(typed, rates = null) {
  let q = String(typed).trim();
  if (!q || q.length > 200 || /^[a-z]+:/i.test(q)) return null;
  const asked = q.startsWith('=');
  q = q.replace(/^=\s*/, '').replace(/\s*[=?]\s*$/, '');
  for (const m of q.matchAll(/(?<=\s)(?:to|in|into|as)(?=\s)|->|→|=/gi)) {
    const [left, right] = [q.slice(0, m.index), q.slice(m.index + m[0].length)];
    const to = unitOf(right);
    const from = to && amount(left, unitOf);
    if (from && from.what.kind === to.kind) {
      const value = convert(from.value, from.what, to);
      if (!Number.isFinite(value)) return null;
      return { text: `${plain(value, 7, true)} ${to.name}`, copy: plain(value, 10), detail: `${plain(from.value, 7, true)} ${from.what.name}` };
    }
    const code = currencyOf(right);
    const paid = code && amount(left, currencyOf);
    if (paid) {
      if (paid.what === code) return null;
      if (!rates) return { needs: 'rates' };
      const found = exchange(paid.value, paid.what, code, rates);
      if (found) return found;
      return { problem: rates.sets?.length ? `No exchange rate for ${paid.what} to ${code}` : 'No exchange rates: the internet can’t be reached' };
    }
  }
  // Not a date, a telephone number or a version, though they look like sums.
  if (!asked && (/^\d{1,4}([-/.])\d{1,2}\1\d{1,4}$/.test(q) || /^\+?\d+(-\d+){2,}$/.test(q))) return null;
  const work = { count: 0 };
  const value = calculate(q, work);
  if (value == null || !work.count) return null;
  return { text: plain(value, 12, true), copy: plain(value), detail: q.replace(/\s+/g, ' ') };
}
