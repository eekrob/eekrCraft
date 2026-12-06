import { seededRandom, waveSessionSeed } from './wave'

export type WaveViewport = { width: number; height: number; amplitude: number }
export type WaveBulge = { center: number; halfHeight: number; reach: number }
type WaveKnot = { y: number; x: number; slope: number }

const random = seededRandom(waveSessionSeed ^ 0x142964ef)
const turns = 2 + Math.floor(random() * 3)
const harmonic = [random() * Math.PI * 2, random() * Math.PI * 2]
const gain = [.45 + random() * .28, .18 + random() * .3]

function baseline(y: number, { width, height, amplitude: waveScale }: WaveViewport) {
  const progress = y / height
  const a = progress * Math.PI * (turns - .45) + harmonic[0]
  const b = progress * Math.PI * (turns + 1.15) + harmonic[1]
  const amplitude = Math.min(20, width * .093) * waveScale
  return {
    x: width + 5 + amplitude * (gain[0] * Math.sin(a) + gain[1] * Math.sin(b)),
    slope: amplitude * Math.PI * (gain[0] * (turns - .45) * Math.cos(a) + gain[1] * (turns + 1.15) * Math.cos(b)) / height,
  }
}

function knotAt(y: number, viewport: WaveViewport, bulge: WaveBulge): WaveKnot {
  const { x, slope } = baseline(y, viewport)
  const delta = y - bulge.center
  const feather = Math.min(77, viewport.height * .18)
  const edge = (Math.abs(delta) - bulge.halfHeight) / feather
  const amount = Math.max(0, Math.min(1, edge))
  const strength = 1 - amount ** 2 * (3 - 2 * amount)
  const derivative = -6 * amount * (1 - amount) * Math.sign(delta) / feather
  return { y, x: x + bulge.reach * strength, slope: slope + bulge.reach * derivative }
}

export function navigationWavePath(viewport: WaveViewport, bulge: WaveBulge) {
  const { width, height } = viewport
  if (width <= 0 || height <= 0) return ''

  const divisions = Math.ceil(height / 34)
  const points = Array.from({ length: divisions + 1 }, (_, index) => height * index / divisions)
  if (bulge.reach > .05) {
    const feather = Math.min(77, height * .18)
    const edges = [bulge.halfHeight, bulge.halfHeight + feather / 2, bulge.halfHeight + feather]
    points.push(...edges.flatMap((distance) => [bulge.center - distance, bulge.center + distance])
      .filter((point) => point > 0 && point < height))
    points.sort((a, b) => a - b)
  }
  const knots = points.map((point) => knotAt(point, viewport, bulge))
  let path = 'M 0 0 H ' + knots[0].x.toFixed(2)
  for (let index = 1; index < knots.length; index += 1) {
    const start = knots[index - 1]
    const end = knots[index]
    const third = (end.y - start.y) / 3
    if (third <= .001) continue
    path += ` C ${(start.x + start.slope * third).toFixed(2)} ${(start.y + third).toFixed(2)} ${(end.x - end.slope * third).toFixed(2)} ${(end.y - third).toFixed(2)} ${end.x.toFixed(2)} ${end.y.toFixed(2)}`
  }
  return path + ' H 0 Z'
}
