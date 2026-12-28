// Builds the background of the map from the countries of Natural Earth, which are
// in the public domain. Only needed to update the map: the result is committed.
//
//   node scripts/build-countries.mjs <ne_10m_admin_0_countries.geojson>
//
// The source is in https://github.com/nvkelso/natural-earth-vector, folder
// geojson, version 5.1.2. Only the shapes are kept: no name, no other detail.

import { readFileSync, writeFileSync } from 'node:fs'

const OUTPUT = new URL('../web/src/assets/countries.json', import.meta.url)
/** Three decimals are about 100 m, finer than the drawing itself. */
const DECIMALS = 3

const [source] = process.argv.slice(2)
if (!source) {
  console.error('usage: node scripts/build-countries.mjs <ne_10m_admin_0_countries.geojson>')
  process.exit(1)
}

/** Rounds a closed line, without the points that become identical. */
function simplify(ring) {
  const points = ring.map((point) => point.map((value) => Number(value.toFixed(DECIMALS))))
  return points.filter(
    ([x, y], index) => index === 0 || x !== points[index - 1][0] || y !== points[index - 1][1],
  )
}

/** Islets smaller than the rounding are no longer surfaces, nor are their holes. */
function simplifyPolygon(rings) {
  const [outline, ...holes] = rings.map(simplify)
  return outline.length < 4 ? [] : [[outline, ...holes.filter((hole) => hole.length >= 4)]]
}

const countries = JSON.parse(readFileSync(source, 'utf8')).features
const features = countries.map(({ geometry: { type, coordinates } }) => {
  const polygons = type === 'Polygon' ? [coordinates] : coordinates
  return {
    type: 'Feature',
    properties: {},
    geometry: { type: 'MultiPolygon', coordinates: polygons.flatMap(simplifyPolygon) },
  }
})
const content = JSON.stringify({ type: 'FeatureCollection', features })
writeFileSync(OUTPUT, content)
console.log(`${features.length} countries, ${(content.length / 1024 / 1024).toFixed(1)} MB`)
