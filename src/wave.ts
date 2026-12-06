export type WaveViewport = {
  width: number
  height: number
}

type Point = { x: number; y: number }
type Knot = { x: number; y: number; slope: number }
type Segment = { start: Point; handle1: Point; handle2: Point; end: Point }

export type Wave = {
  segments: Segment[]
  path: string
  pointAt: (position: number) => Point
}

const landscapeGuide: Knot[] = [
  { x: 0.747, y: 0, slope: 0.44 },
  { x: 0.818, y: 0.249, slope: 0 },
  { x: 0.59, y: 0.734, slope: 0 },
  { x: 0.637, y: 1, slope: 0.3 },
]

const portraitGuide: Knot[] = [
  { x: 1.035, y: 0, slope: 0.34 },
  { x: 1.105, y: 0.283, slope: 0 },
  { x: 1.026, y: 0.717, slope: -0.55 },
  { x: 0.435, y: 1, slope: -1.72 },
]

export const waveSessionSeed = crypto.getRandomValues(new Uint32Array(1))[0]

export function seededRandom(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0
    let value = Math.imul(seed ^ (seed >>> 15), seed | 1)
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296
  }
}

const random = seededRandom(waveSessionSeed)
const segmentCount = 3 + Math.floor(random() * 3)
const frequency = 2.5 + random() * 2
const phase = random() * Math.PI * 2
const shift = (random() - .5) * .028
const amplitude = .016 + random() * .028
const shares = Array.from({ length: segmentCount + 1 }, (_, index) => {
  if (index === 0 || index === segmentCount) return index / segmentCount
  return (index + (random() - .5) * .51) / segmentCount
})

function guideAt(guide: Knot[], position: number) {
  const index = guide.findIndex(({ y }) => y > position)
  const end = guide[index === -1 ? guide.length - 1 : Math.max(1, index)]
  const start = guide[guide.indexOf(end) - 1]
  const span = end.y - start.y
  const t = clamp((position - start.y) / span)
  const a = 1 - t
  return a ** 3 * start.x + 3 * a ** 2 * t * (start.x + start.slope * span / 3)
    + 3 * a * t ** 2 * (end.x - end.slope * span / 3) + t ** 3 * end.x
}

function perturb(position: number) {
  return shift + amplitude * Math.sin(position * Math.PI) * Math.sin(position * Math.PI * frequency + phase)
}

function buildKnots(guide: Knot[]) {
  const x = (position: number) => guideAt(guide, position) + perturb(position)
  return shares.map((y): Knot => {
    const before = Math.max(0, y - .001)
    const after = Math.min(1, y + .001)
    return { x: x(y), y, slope: (x(after) - x(before)) / (after - before) }
  })
}

const landscape = buildKnots(landscapeGuide)
const portrait = buildKnots(portraitGuide)
const landscapeMotion = shares.map((share) => Math.sin(2 * Math.PI * share + .2))
const horizontalKnots = shares.map((share) => {
  const angle = 2 * Math.PI * share - .35
  const normal = .58 * Math.sin(angle) + perturb(share) * 6
  return { share, normal }
})

function mix(start: number, end: number, amount: number) {
  return start + (end - start) * amount
}

function clamp(amount: number) {
  return Math.max(0, Math.min(1, amount))
}

function toCoordinates(point: Point) {
  return `${point.x.toFixed(2)} ${point.y.toFixed(2)}`
}

export function getWave({ width, height }: WaveViewport, linearProgress: number): Wave {
  const progress = clamp(linearProgress)
  const aspect = width / Math.max(1, height)
  const aspectProgress = clamp((1.12 - aspect) / 0.39)
  const compactProgress = clamp((680 - width) / 250)
  const portraitProgress = Math.max(aspectProgress, compactProgress)
  const portraitShare = portraitProgress ** 2 * (3 - 2 * portraitProgress)
  const travel = 1 - (1 - progress) ** 2.2
  const offset = (travel - 1) * mix(0.92, 1.245, portraitShare)
  const swell = Math.sin(Math.PI * progress) ** 2
  const ripple = Math.sin(2 * Math.PI * progress) * swell

  const knots = landscape.map((knot, index) => {
    const narrowKnot = portrait[index]

    return {
      x: (mix(knot.x, narrowKnot.x, portraitShare) + offset
        + swell * (.026 + .061 * landscapeMotion[index]) + ripple * .035 * Math.sin(knot.y * 6 - .4)) * width,
      y: mix(knot.y, narrowKnot.y, portraitShare) * height,
      slope: mix(knot.slope, narrowKnot.slope, portraitShare),
    }
  })

  const segments: Segment[] = knots.slice(0, -1).map((start, index) => {
    const end = knots[index + 1]
    const heightFraction = (end.y - start.y) / Math.max(1, height)
    const handleHeight = (end.y - start.y) / 3
    const handleWidth = heightFraction * width / 3

    return {
      start,
      handle1: { x: start.x + start.slope * handleWidth, y: start.y + handleHeight },
      handle2: { x: end.x - end.slope * handleWidth, y: end.y - handleHeight },
      end,
    }
  })

  const curve = segments.map(({ handle1, handle2, end }) =>
    `C ${toCoordinates(handle1)} ${toCoordinates(handle2)} ${toCoordinates(end)}`,
  ).join(' ')

  return {
    segments,
    path: `M 0 0 L ${toCoordinates(knots[0])} ${curve} L 0 ${height} Z`,
    pointAt(position) {
      const y = clamp(position) * height
      const { start, handle1, handle2, end } =
        segments.find((segment) => y <= segment.end.y) ?? segments[segments.length - 1]

      // The handles are evenly spaced vertically, so curve time is linear in y.
      const t = (y - start.y) / Math.max(0.001, end.y - start.y)
      const s = 1 - t
      const x = s ** 3 * start.x + 3 * s ** 2 * t * handle1.x
        + 3 * s * t ** 2 * handle2.x + t ** 3 * end.x

      return { x, y }
    },
  }
}

export type WaveScene = 'auth' | 'settings' | 'profile' | 'tour' | 'final' | 'done'

function blendPoint(a: Point, b: Point, amount: number): Point {
  return { x: mix(a.x, b.x, amount), y: mix(a.y, b.y, amount) }
}

function cubicPoint({ start, handle1, handle2, end }: Segment, t: number): Point {
  const s = 1 - t
  return {
    x: s ** 3 * start.x + 3 * s ** 2 * t * handle1.x + 3 * s * t ** 2 * handle2.x + t ** 3 * end.x,
    y: s ** 3 * start.y + 3 * s ** 2 * t * handle1.y + 3 * s * t ** 2 * handle2.y + t ** 3 * end.y,
  }
}

function horizontalWave({ width, height }: WaveViewport, scene: WaveScene) {
  const depth = Math.min(280, Math.max(height < 570 ? 178 : 204, height * .255))
  const offsets = { auth: 0, settings: 0, profile: -9, tour: -17, final: -depth - 84, done: -depth - 84 }
  const position = depth + offsets[scene]
  const swell = Math.min(32, width * .074)
  const knots = horizontalKnots.map(({ share, normal }, index) => {
    const previous = horizontalKnots[Math.max(0, index - 1)]
    const following = horizontalKnots[Math.min(horizontalKnots.length - 1, index + 1)]
    const slope = (following.normal - previous.normal) / (following.share - previous.share)
    return { x: width * share, y: position + normal * swell, slope: slope * swell / Math.max(1, width) }
  })
  return knots.slice(0, -1).map((start, index): Segment => {
    const end = knots[index + 1]
    const space = (end.x - start.x) / 3
    return {
      start,
      handle1: { x: start.x + space, y: start.y + start.slope * space },
      handle2: { x: end.x - space, y: end.y - end.slope * space },
      end,
    }
  })
}

function edgeRoute(vertical: Point, horizontal: Point, amount: number): Point {
  const turn = .62
  return amount < turn
    ? { x: mix(vertical.x, horizontal.x, amount / turn), y: vertical.y }
    : { x: horizontal.x, y: mix(vertical.y, horizontal.y, (amount - turn) / (1 - turn)) }
}

export function getJourneyWave(viewport: WaveViewport, from: WaveScene, to: WaveScene, progress: number, strength = 1): Wave {
  const t = clamp(progress)
  if (from === 'auth' && t === 0 || to === 'auth' && t === 1 || from === 'auth' && to === 'auth') return getWave(viewport, 1)
  const amount = t * t * (3 - 2 * t)
  const curveFor = (scene: WaveScene) => scene === 'auth' ? getWave(viewport, 1).segments : horizontalWave(viewport, scene)
  const first = curveFor(from)
  const second = curveFor(to)
  const rotating = from === 'auth' || to === 'auth'
  const breath = from === to ? 0 : Math.sin(Math.PI * amount) ** 2 * strength

  const segments = first.map((a, index): Segment => {
    const b = second[index]
    const start = blendPoint(a.start, b.start, amount)
    const end = blendPoint(a.end, b.end, amount)
    const handle1 = blendPoint(a.handle1, b.handle1, amount)
    const handle2 = blendPoint(a.handle2, b.handle2, amount)

    if (rotating) {
      const turn = from === 'auth' ? amount : 1 - amount
      const route = (p: Point, q: Point) => from === 'auth' ? edgeRoute(p, q, turn) : edgeRoute(q, p, turn)
      if (index === 0) {
        const edge = route(a.start, b.start)
        handle1.x += (edge.x - start.x) * .75
        handle1.y += (edge.y - start.y) * .75
        return { start: edge, handle1, handle2, end }
      }
      if (index === first.length - 1) {
        const edge = route(a.end, b.end)
        handle2.x += (edge.x - end.x) * .75
        handle2.y += (edge.y - end.y) * .75
        return { start, handle1, handle2, end: edge }
      }
    } else {
      const shift = (point: Point) => { point.y -= breath * (16 + 47 * Math.sin(point.x / Math.max(1, viewport.width) * Math.PI)) }
      const points = [start, handle1, handle2, end]
      points.forEach(shift)
    }
    return { start, handle1, handle2, end }
  })

  const start = segments[0].start
  const end = segments[segments.length - 1].end
  const curve = segments.map((segment) => 'C ' + [segment.handle1, segment.handle2, segment.end].map(toCoordinates).join(' ')).join(' ')
  return {
    segments,
    path: 'M ' + toCoordinates(start) + ' ' + curve + ' L ' + end.x + ' ' + viewport.height
      + ' L 0 ' + viewport.height + ' L 0 ' + start.y + ' Z',
    pointAt(position) {
      const part = clamp(position) * segments.length
      const index = Math.min(segments.length - 1, Math.floor(part))
      return cubicPoint(segments[index], part - index)
    },
  }
}
