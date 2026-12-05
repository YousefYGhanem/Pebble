// Reference values from the real adhan library (run: node gen.mjs <path to node_modules/adhan> > reference.json).
// Same settings as app/main/prayer.ts. Each row: [lat, lng, method, madhab, year, month(1-12), day, [fajr, dhuhr, asr, maghrib, isha] in Unix ms].
import { createRequire } from 'node:module'
import { writeFileSync } from 'node:fs'
const require = createRequire(import.meta.url)
const { CalculationMethod, Coordinates, Madhab, PolarCircleResolution, PrayerTimes } = require(process.argv[2] ?? 'adhan')
const methods = ['MuslimWorldLeague', 'Egyptian', 'Karachi', 'UmmAlQura', 'Dubai', 'MoonsightingCommittee', 'NorthAmerica', 'Kuwait', 'Qatar', 'Singapore', 'Tehran', 'Turkey']
const cities = [[21.4225, 39.8262], [30.0444, 31.2357], [24.8607, 67.0011], [51.5074, -0.1278], [40.7128, -74.006], [-6.2088, 106.8456], [41.0082, 28.9784], [35.6892, 51.389], [59.9139, 10.7522], [69.6492, 18.9553], [-33.8688, 151.2093]]
const dates = [[2025, 1, 15], [2025, 3, 20], [2025, 6, 21], [2025, 9, 22], [2025, 12, 21], [2028, 2, 29], [2025, 5, 25], [2025, 7, 10]]
const rows = []
for (const [lat, lng] of cities) for (const method of methods) for (const madhab of ['shafi', 'hanafi']) for (const [y, m, d] of dates) {
  const params = CalculationMethod[method]()
  params.madhab = madhab === 'hanafi' ? Madhab.Hanafi : Madhab.Shafi
  params.polarCircleResolution = PolarCircleResolution.AqrabYaum
  const p = new PrayerTimes(new Coordinates(lat, lng), new Date(y, m - 1, d), params)
  rows.push([lat, lng, method, madhab, y, m, d, ['fajr', 'dhuhr', 'asr', 'maghrib', 'isha'].map(n => p[n].getTime())])
}
writeFileSync(new URL('./reference.json', import.meta.url), JSON.stringify(rows))
console.log(rows.length, 'rows')
