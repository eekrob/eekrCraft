import type { Wave, WaveViewport } from './wave'

type Particle = {
  x: number
  y: number
  vx: number
  vy: number
  age: number
  lifetime: number
  size: number
  opacity: number
  phase: number
  frequency: number
  sway: number
  sprite: number
}

type Emission = { horizontal?: boolean; burst?: boolean; ambient?: boolean; density?: number }

const spriteSize = 64
const maxCanvasPixels = 4_000_000
const maxParticles = 550
const white = '249, 253, 248'

function randomBetween(min: number, max: number) {
  return min + (max - min) * Math.random()
}

function makeSprite(color: string, sparkle: boolean) {
  const sprite = document.createElement('canvas')
  sprite.width = sprite.height = spriteSize
  const context = sprite.getContext('2d')
  if (!context) return sprite

  const center = spriteSize / 2
  const glow = context.createRadialGradient(center, center, 0, center, center, center)
  glow.addColorStop(0, `rgba(${color}, .58)`)
  glow.addColorStop(0.27, `rgba(${color}, .22)`)
  glow.addColorStop(0.58, `rgba(${color}, .045)`)
  glow.addColorStop(1, `rgba(${color}, 0)`)
  context.fillStyle = glow
  context.fillRect(0, 0, spriteSize, spriteSize)

  context.translate(center, center)
  context.fillStyle = `rgb(${color})`
  context.beginPath()

  if (sparkle) {
    context.moveTo(0, -16)
    context.quadraticCurveTo(1.7, -1.7, 11, 0)
    context.quadraticCurveTo(1.7, 1.7, 0, 16)
    context.quadraticCurveTo(-1.7, 1.7, -11, 0)
    context.quadraticCurveTo(-1.7, -1.7, 0, -16)
  } else {
    context.arc(0, 0, 7.5, 0, Math.PI * 2)
  }

  context.fill()
  return sprite
}

export function createStarfield(canvas: HTMLCanvasElement, accent: string) {
  const context = canvas.getContext('2d')
  const particles: Particle[] = []
  const color = /^#[\da-f]{6}$/i.test(accent) ? accent : '#a5d6a7'
  const tint = [1, 3, 5].map((index) => Math.round(parseInt(color.slice(index, index + 2), 16) * .85 + 255 * .15)).join(', ')
  let sprites: HTMLCanvasElement[] = []
  let width = 0
  let height = 0
  let emissionRemainder = 0
  let previousLeft = 0
  let previousRight = 0

  function resize(viewport: WaveViewport) {
    if (!context || viewport.width <= 0 || viewport.height <= 0) return

    if (width > 0 && height > 0) {
      const scaleX = viewport.width / width
      const scaleY = viewport.height / height
      for (const particle of particles) {
        particle.x *= scaleX
        particle.y *= scaleY
      }
    }

    width = viewport.width
    height = viewport.height
    const pixelRatio = Math.min(window.devicePixelRatio || 1, 1.75,
      Math.sqrt(maxCanvasPixels / (width * height)))
    canvas.width = Math.max(1, Math.round(width * pixelRatio))
    canvas.height = Math.max(1, Math.round(height * pixelRatio))
    context.setTransform(canvas.width / width, 0, 0, canvas.height / height, 0, 0)
    previousLeft = previousRight = 0
  }

  function emitParticles(wave: Wave, progress: number, dt: number, emission: Emission) {
    const intensity = Math.sin(Math.PI * progress) ** 0.65
    const rate = emission.ambient ? 22 : (110 + Math.min(height / 1080, 1) * 145)
      * (0.18 + 0.82 * intensity) * (emission.burst ? 1.65 : 1)
    emissionRemainder += rate * (emission.density ?? 1) * Math.min(dt, 0.05)

    const count = Math.floor(emissionRemainder)
    emissionRemainder -= count
    const distanceScale = Math.min(1, Math.max(0.55, width / 1150))

    for (let index = 0; index < count && particles.length < maxParticles; index += 1) {
      const point = emission.ambient ? { x: randomBetween(0, width), y: randomBetween(0, height) }
        : wave.pointAt(Math.random())
      if (point.x < -5 || point.x > width + 5) continue

      const sparkle = Math.random() < 0.11
      const tint = Math.random() < 0.55 ? 0 : 1
      const course = emission.horizontal ? -Math.PI / 2 + randomBetween(-1.95, 1.95)
        : (Math.random() < 0.83 ? Math.PI : 0) + randomBetween(-1.25, 1.25)
      const speed = emission.ambient ? randomBetween(6, 24)
        : (28 + Math.random() ** 1.65 * 245) * distanceScale * (emission.burst ? 1.35 : 1)
      const size = sparkle ? randomBetween(2.6, 5) : 1 + Math.random() ** 2.5 * 4

      particles.push({
        ...point,
        vx: Math.cos(course) * speed,
        vy: Math.sin(course) * speed,
        age: 0,
        lifetime: emission.ambient ? randomBetween(1.05, 2.2) : randomBetween(0.52, 1.24),
        size,
        opacity: emission.ambient ? randomBetween(.15, .41) : randomBetween(0.42, 0.98),
        phase: randomBetween(0, Math.PI * 2),
        frequency: randomBetween(8, 21),
        sway: randomBetween(1, 12) * distanceScale,
        sprite: tint + (sparkle ? 2 : 0),
      })
    }
  }

  function frame(wave: Wave, progress: number, dt: number, emission: boolean, style: Emission = {}) {
    if (!context || width <= 0 || height <= 0) return false

    if (previousRight > previousLeft) {
      context.clearRect(previousLeft, 0, previousRight - previousLeft, height)
    }

    if (emission && progress > 0 && progress < 1) {
      emitParticles(wave, progress, dt, style)
    }

    if (particles.length && !sprites.length) {
      sprites = [
        makeSprite(white, false), makeSprite(tint, false),
        makeSprite(white, true), makeSprite(tint, true),
      ]
    }

    let activeCount = 0
    let left = width
    let right = 0

    for (const particle of particles) {
      particle.age += dt
      if (particle.age >= particle.lifetime) continue
      particles[activeCount++] = particle

      const { age, lifetime, vx, vy, phase, frequency, sway, size, opacity } = particle
      const life = age / lifetime
      const easeIn = Math.min(1, age / 0.075)
      const flicker = 0.76 + 0.24 * Math.sin(age * frequency + phase)
      const driftPhase = phase + age * 5
      const x = particle.x + vx * age * (1 - life * 0.28)
        + (Math.sin(driftPhase) - Math.sin(phase)) * sway
      const y = particle.y + vy * age + 17 * age ** 2
        + (Math.cos(driftPhase) - Math.cos(phase)) * sway * 0.6
      const radius = size * (particle.sprite < 2 ? 1.9 : 1.4)

      if (x + radius < 0 || x - radius > width || y + radius < 0 || y - radius > height) {
        continue
      }

      context.globalAlpha = easeIn * opacity * flicker * (1 - life) ** 1.4
      context.drawImage(sprites[particle.sprite], x - radius, y - radius, radius * 2, radius * 2)
      left = Math.min(left, x - radius)
      right = Math.max(right, x + radius)
    }

    particles.length = activeCount
    context.globalAlpha = 1
    previousLeft = Math.floor(left) - 1
    previousRight = Math.ceil(right) + 1
    return activeCount > 0
  }

  function clear() {
    particles.length = 0
    sprites = []
    emissionRemainder = 0
    previousLeft = previousRight = 0
    width = height = 0
    canvas.width = canvas.height = 0
  }

  return { resize, frame, clear }
}
