// Checks ui/calc.js, the answers in the address bar (Q-53). node tools/test_calc.js
const path = require('path');
const { pathToFileURL } = require('url');

const RATES = { sets: [
  { source: 'European Central Bank', date: '2026-12-24', rates: { EUR: 1, USD: 1.25, GBP: 0.8, JPY: 160, INR: 100 } },
  { source: 'Daily rates', date: '2026-12-25', rates: { EUR: 1, USD: 2, AED: 7.345, BTC: 0.00001, INR: 101 } },
] };

// typed -> the number to copy (null: no answer)
const CASES = {
  '2+2': '4', '2 + 2 =': '4', '=7': null, '= 6*7': '42', '0.1+0.2': '0.3', '10/4': '2.5', '10 ÷ 4 × 2': '5', '2^10': '1024', '-2^2': '-4', '2**3': '8',
  '2^3^2': '512', '(1+2)*3': '9', '2(3+4)': '14', '(1+2': '3', 'sqrt(16)': '4', '√9': '3', '√9+1': '4', '2 pi': '6.28318530718', '2*pi': '6.28318530718', 'sin(0)': '0', '5!': '120',
  '20% of 150': '30', '150 + 20%': '180', '150 - 20%': '120', '10% + 5%': '0.15', '50%': '0.5', '200 * 10%': '20', '1,000 + 1': '1001', '1,250,000/2': '625000',
  '1,5 + 1': '2.5', '10 mod 3': '1', '3 x 4': '12', '3x4': '12', '1e3+1': '1001', '9007199254740991+0': '9007199254740991', '10^20': '1e20', '1/3': '0.333333333333',
  '1/0': null, '5+': null, '+5': null, '42': null, '3.14': null, 'pi': null, 'hello': null, 'hello world': null, 'c++': null, 'c-3po': null, '192.168.1.1': null, 'example.com': null,
  'example.com/a-b': null, '2026-12-25': null, '25/12/2026': null, '555-123-4567': null, '+971 50 123 4567': null, 'windows 11': null, 'https://a.b/1+1': null, 'constructor(1)': null, '2 toString': null,
  '10 km to miles': '6.213711922', '10km in mi': '6.213711922', '5 in in cm': '12.7', '5 in to cm': '12.7', 'inch to cm': '2.54', '5 ft 11 in to cm': '180.34', "5'11\" in cm": '180.34', '5 feet to metres': '1.524',
  '100 f to c': '37.77777778', '37 °C in °F': '98.6', '-40 c to f': '-40', '0 c to k': '273.15', '70 kg to lbs': '154.3235835', '5 pounds to kg': '2.26796185', '1 gb to mb': '1000', '1 GiB in MB': '1073.741824',
  '100 mbps to MB/s': '12.5', '1 day in minutes': '1440', '2 hours 30 minutes to min': '150', '1 h and 15 min to minutes': '75', '30 mpg to l/100km': '7.8404861', '7 l/100km to km/l': '14.28571429', '1 cup to ml': '236.5882365',
  '(2+3) km to m': '5000', '1,000 m to km': '1', '1000 sq ft to m2': '92.90304', '1 hp to kw': '0.7456998716', '180 deg to rad': '3.141592654', '10 km to kg': null, '10 foo to bar': null, 'go to bed': null, 'flights to paris': null,
  'how to boil 2 eggs in 5 min': null, 'back in black': null, 'made in china': null, '10 km': null,
  '100 usd to eur': '80.00', '$100 in eur': '80.00', '100$ to €': '80.00', '€50 in £': '40', '£1,000 to usd': '1562.50', '100 dollars to pounds': '64.00', '5 pounds to euros': '6.25', '1 jpy to eur': '0.00625', 'eur to usd': '1.25',
  '1000 yen in usd': '7.81', '100 eur to jpy': '16000', 'usd to usd': null, '100 usd to aed': '367.25', '100 USD = INR': '8000', '(10+5) eur to usd': '18.75',
};

import(pathToFileURL(path.join(__dirname, '..', 'ui', 'calc.js'))).then(({ answerFor }) => {
  let failed = 0;
  const same = (a, b) => a === b || (a != null && b != null && Number(a) === Number(b) && !/e/.test(a + b));
  for (const [typed, want] of Object.entries(CASES)) {
    const got = answerFor(typed, RATES);
    if (!same(got?.copy ?? null, want)) { failed++; console.log(`FAIL "${typed}" :: ${JSON.stringify(got)}, not ${want}`); }
  }
  const is = (name, got, want) => { if (JSON.stringify(got) !== JSON.stringify(want)) { failed++; console.log(`FAIL ${name} :: ${JSON.stringify(got)}`); } };
  is('reading', answerFor('1000000*1.5'), { text: '1,500,000', copy: '1500000', detail: '1000000*1.5' });
  is('a unit', answerFor('5 ft 11 in to cm'), { text: '180.34 cm', copy: '180.34', detail: '71 in' });
  is('one bank for both', answerFor('100 usd to eur', RATES), { text: '80 EUR', copy: '80', rated: true, detail: 'European Central Bank, 24 Dec' });
  is('never two tables at once', answerFor('100 usd to aed', RATES), { text: '367.25 AED', copy: '367.25', rated: true, detail: 'Daily rates, 25 Dec' });
  is('asks for rates', answerFor('100 usd to eur'), { needs: 'rates' });
  is('and not for units', answerFor('5 pounds to kg').needs, undefined);
  is('without internet', answerFor('100 usd to eur', { sets: [] }), { problem: 'No exchange rates: the internet can’t be reached' });
  is('long input is quick', (() => { const t = Date.now(); answerFor('('.repeat(199)); answerFor('1 '.repeat(100)); answerFor('5 to '.repeat(40)); return Date.now() - t < 300; })(), true);
  console.log(failed ? `${failed} failed` : `calc: ${Object.keys(CASES).length + 8} passed`);
  process.exit(failed ? 1 : 0);
});
