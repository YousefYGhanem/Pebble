// Weather from Open-Meteo: the city's coordinates once (in the first run that works), then the weather every 15 minutes.
const ICON = code => code === 0 ? '☀️' : code <= 3 ? '⛅' : code <= 48 ? '🌫️' : code <= 67 ? '🌧️' : code <= 77 ? '❄️' : code <= 82 ? '🌦️' : '⛈️'

/** The place's page on MSN Weather: base64 JSON is how that site takes a name and coordinates. */
const forecast = (name, lat, lon, unit) => {
  const place = JSON.stringify({ l: name, x: String(lon), y: String(lat) })
  const loc = btoa(String.fromCharCode(...new TextEncoder().encode(place)))
  return `https://www.msn.com/en-us/weather/forecast/in-${encodeURIComponent(name)}?loc=${encodeURIComponent(loc)}&weadegreetype=${unit === 'fahrenheit' ? 'F' : 'C'}`
}

module.exports = async pebble => {
  const { city, unit, rainAlert } = pebble.settings
  const f = unit === 'fahrenheit' ? 'fahrenheit' : 'celsius'
  let place // looked up in the first run that has a network, so starting offline is one failed run, not a dead connector

  pebble.every('15m', async () => {
    if (!place) {
      const geo = await pebble.fetchJSON(`https://geocoding-api.open-meteo.com/v1/search?count=1&language=${(pebble.locale || 'en').slice(0, 2)}&name=${encodeURIComponent(city)}`)
      place = geo.results && geo.results[0]
      if (!place) throw new Error(pebble.t('unknown', { city }))
    }
    const w = await pebble.fetchJSON(`https://api.open-meteo.com/v1/forecast?latitude=${place.latitude}&longitude=${place.longitude}` +
      `&current=temperature_2m,weather_code&minutely_15=precipitation&forecast_minutely_15=4&temperature_unit=${f}&timezone=auto`)
    const t = Math.round(w.current.temperature_2m), icon = ICON(w.current.weather_code)
    pebble.widget('now', { kind: 'chip', text: `${icon} ${t}°` })
    const rainSoon = (w.minutely_15?.precipitation ?? []).slice(0, 4).some(p => p >= 0.2)
    pebble.widget('card', { kind: 'card', title: place.name, icon, text: `${t}°`, lines: [pebble.t(rainSoon ? 'rain' : 'dry')], link: forecast(place.name, place.latitude, place.longitude, f) })
    if (rainAlert && rainSoon && !pebble.store.get('warned')) pebble.notify({ title: pebble.t('coming'), body: pebble.t('soon', { city: place.name }) })
    pebble.store.set('warned', rainSoon)
  })
}
module.exports.forecast = forecast
