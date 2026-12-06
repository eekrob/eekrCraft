import { useRef, useState } from 'react'
import type { CSSProperties } from 'react'
import { Range } from './JourneyControls'
import type { SkinModel } from './skins'
import './skin.css'

type Surface = { x: number; y: number; width: number; height: number; depth: number; uv: [number, number]; mirror?: boolean; overlay?: [number, number] }

function Part({ surface, texture, textureHeight, outer = false }: { surface: Surface; texture: string; textureHeight: number; outer?: boolean }) {
  const { x, y, width, height, depth, uv, mirror, overlay } = surface
  const [u, v] = outer && overlay ? overlay : uv
  const faces = [
    { angle: 'rotateY(0deg)', push: depth, sx: u + depth, sy: v + depth, w: width, h: height },
    { angle: 'rotateY(180deg)', push: depth, sx: u + depth * 2 + width, sy: v + depth, w: width, h: height },
    { angle: 'rotateY(-90deg)', push: width, sx: u, sy: v + depth, w: depth, h: height },
    { angle: 'rotateY(90deg)', push: width, sx: u + depth + width, sy: v + depth, w: depth, h: height },
    { angle: 'rotateX(90deg)', push: height, sx: u + depth, sy: v, w: width, h: depth },
    { angle: 'rotateX(-90deg)', push: height, sx: u + depth + width, sy: v, w: width, h: depth },
  ]
  const measure = (value: number) => value * 5 + 'px'
  return <div className="skin-part" style={{ left: measure(x), top: measure(y), transform: outer ? 'scale(1.09)' : undefined }}>
    {faces.map((face) => <div key={face.angle} className="skin-face"
      style={{ width: measure(face.w), height: measure(face.h),
        transform: `translate(-50%, -50%) ${face.angle} translateZ(${measure(face.push / 2)})` }}>
      <div style={{ backgroundImage: `url("${texture}")`, backgroundSize: `320px ${measure(textureHeight)}`,
        backgroundPosition: `${measure(-face.sx)} ${measure(-face.sy)}`, transform: mirror ? 'scaleX(-1)' : undefined }} />
    </div>)}
  </div>
}

export function SkinPreview({ texture, textureHeight, model }: { texture: string; textureHeight: number; model: SkinModel }) {
  const [turn, setTurn] = useState(28)
  const [pitch, setPitch] = useState(-12)
  const [zoom, setZoom] = useState(100)
  const drag = useRef<{ id: number; x: number; y: number } | null>(null)
  const modern = textureHeight === 64
  const arm = model === 'slim' && modern ? 3 : 4
  const parts: Surface[] = [
    { x: 0, y: -12, width: 8, height: 8, depth: 8, uv: [0, 0], overlay: [32, 0] },
    { x: 0, y: -2, width: 8, height: 12, depth: 4, uv: [16, 16], overlay: modern ? [16, 32] : undefined },
    { x: -4 - arm / 2, y: -2, width: arm, height: 12, depth: 4, uv: [40, 16], overlay: modern ? [40, 32] : undefined },
    { x: 4 + arm / 2, y: -2, width: arm, height: 12, depth: 4, uv: modern ? [32, 48] : [40, 16], mirror: !modern, overlay: modern ? [48, 48] : undefined },
    { x: -2, y: 10, width: 4, height: 12, depth: 4, uv: [0, 16], overlay: modern ? [0, 32] : undefined },
    { x: 2, y: 10, width: 4, height: 12, depth: 4, uv: modern ? [16, 48] : [0, 16], mirror: !modern, overlay: modern ? [0, 48] : undefined },
  ]
  const modelStyle = { transform: `scale(${zoom / 100}) rotateX(${pitch}deg) rotateY(${turn}deg)` } as CSSProperties
  return <>
    <div className="skin-stage" role="img" aria-label="Трёхмерная модель скина"
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId)
        drag.current = { id: event.pointerId, x: event.clientX, y: event.clientY }
      }}
      onPointerMove={(event) => {
        if (drag.current?.id !== event.pointerId) return
        const dx = event.clientX - drag.current.x
        const dy = event.clientY - drag.current.y
        drag.current = { id: event.pointerId, x: event.clientX, y: event.clientY }
        setTurn((value) => ((value + dx) % 360 + 360) % 360)
        setPitch((value) => Math.max(-60, Math.min(60, value - dy)))
      }}
      onLostPointerCapture={() => { drag.current = null }}>
      <div className="skin-model" style={modelStyle}>
        {parts.flatMap((part) => {
          const key = `${part.x}:${part.y}`
          const base = <Part key={key} surface={part} texture={texture} textureHeight={textureHeight} />
          return part.overlay
            ? [base, <Part key={key + ':overlay'} surface={part} texture={texture} textureHeight={textureHeight} outer />]
            : [base]
        })}
      </div>
    </div>
    <div className="settings-form-grid">
      <Range label="Поворот" value={turn} min={0} max={360} unit="°" onChange={setTurn} />
      <Range label="Приближение" value={zoom} min={65} max={130} unit="%" onChange={setZoom} />
    </div>
  </>
}
