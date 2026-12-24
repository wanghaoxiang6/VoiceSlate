import { useEffect, useMemo, useRef, useState } from 'react'
import { Camera, CornerDownLeft, X } from 'lucide-react'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { cancelScreenshotCapture, completeScreenshotCapture } from '../lib/tauri'
import { useAppStore } from '../stores/appStore'

type Point = { x: number; y: number }
type ArmedViewport = { x: number; y: number; width: number; height: number }

export function ScreenshotOverlay() {
  const uiLanguage = useAppStore((s) => s.config.ui_language)
  const isZh = uiLanguage === 'zh'
  const rootRef = useRef<HTMLDivElement | null>(null)
  const [dragStart, setDragStart] = useState<Point | null>(null)
  const [dragCurrent, setDragCurrent] = useState<Point | null>(null)
  const [busy, setBusy] = useState(false)
  const [armedViewport, setArmedViewport] = useState<ArmedViewport | null>(null)

  const selection = useMemo(() => {
    if (!dragStart || !dragCurrent) return null
    const x = Math.min(dragStart.x, dragCurrent.x)
    const y = Math.min(dragStart.y, dragCurrent.y)
    const width = Math.abs(dragCurrent.x - dragStart.x)
    const height = Math.abs(dragCurrent.y - dragStart.y)
    return { x, y, width, height }
  }, [dragCurrent, dragStart])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        void handleCancel()
      }
      if (event.key === 'Enter' && selection && selection.width >= 4 && selection.height >= 4) {
        void finishSelection(selection)
      }
    }

    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [selection])

  useEffect(() => {
    let cancelled = false
    let unlisten: (() => void) | null = null

    listen<ArmedViewport>('screenshot:armed', (event) => {
      if (!cancelled) {
        setArmedViewport(event.payload)
      }
    })
      .then((dispose) => {
        if (cancelled) {
          dispose()
        } else {
          unlisten = dispose
        }
      })
      .catch((error) => {
        console.error('Failed to listen for screenshot:armed:', error)
      })

    return () => {
      cancelled = true
      unlisten?.()
    }
  }, [])

  const toLocalPoint = (clientX: number, clientY: number): Point => {
    const rect = rootRef.current?.getBoundingClientRect()
    if (!rect) {
      return { x: clientX, y: clientY }
    }
    return {
      x: clientX - rect.left,
      y: clientY - rect.top,
    }
  }

  const handlePointerDown = (event: React.PointerEvent<HTMLDivElement>) => {
    if (busy) return
    const point = toLocalPoint(event.clientX, event.clientY)
    setDragStart(point)
    setDragCurrent(point)
  }

  const handlePointerMove = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!dragStart || busy) return
    setDragCurrent(toLocalPoint(event.clientX, event.clientY))
  }

  const handlePointerUp = async (event: React.PointerEvent<HTMLDivElement>) => {
    if (!dragStart || busy) return
    const point = toLocalPoint(event.clientX, event.clientY)
    const next = {
      x: Math.min(dragStart.x, point.x),
      y: Math.min(dragStart.y, point.y),
      width: Math.abs(point.x - dragStart.x),
      height: Math.abs(point.y - dragStart.y),
    }
    setDragCurrent(point)
    if (next.width >= 4 && next.height >= 4) {
      await finishSelection(next)
    } else {
      setDragStart(null)
      setDragCurrent(null)
    }
  }

  const handleCancel = async () => {
    if (busy) return
    setBusy(true)
    try {
      await cancelScreenshotCapture()
      await getCurrentWindow().hide()
    } finally {
      setBusy(false)
      setDragStart(null)
      setDragCurrent(null)
    }
  }

  const finishSelection = async (nextSelection: {
    x: number
    y: number
    width: number
    height: number
  }) => {
    if (busy) return
    setBusy(true)
    try {
      const rect = rootRef.current?.getBoundingClientRect()
      const scaleX =
        armedViewport && rect && rect.width > 0
          ? armedViewport.width / rect.width
          : window.devicePixelRatio || 1
      const scaleY =
        armedViewport && rect && rect.height > 0
          ? armedViewport.height / rect.height
          : window.devicePixelRatio || 1

      await completeScreenshotCapture({
        x: nextSelection.x * scaleX,
        y: nextSelection.y * scaleY,
        width: nextSelection.width * scaleX,
        height: nextSelection.height * scaleY,
      })
      await getCurrentWindow().hide()
    } catch (error) {
      console.error('Failed to complete screenshot capture:', error)
    } finally {
      setBusy(false)
      setDragStart(null)
      setDragCurrent(null)
    }
  }

  return (
    <div
      ref={rootRef}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      className="relative h-screen w-screen overflow-hidden cursor-crosshair select-none"
      style={{
        background:
          'radial-gradient(circle at top, rgba(255,255,255,0.08), transparent 32%), rgba(12, 18, 24, 0.38)',
        backdropFilter: 'blur(2px)',
      }}
    >
      <div className="pointer-events-none absolute inset-0 bg-[linear-gradient(rgba(255,255,255,0.045)_1px,transparent_1px),linear-gradient(90deg,rgba(255,255,255,0.045)_1px,transparent_1px)] bg-[size:28px_28px]" />

      <div className="absolute left-6 top-6 max-w-[360px] rounded-[28px] border border-white/15 bg-black/45 px-5 py-4 text-white shadow-[0_22px_80px_rgba(0,0,0,0.34)] backdrop-blur-xl">
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-[16px] bg-white/12">
            <Camera size={18} />
          </div>
          <div>
            <p className="text-[15px] font-semibold">
              {isZh ? '区域截图已就绪' : 'Region capture is armed'}
            </p>
            <p className="mt-1 text-[12px] text-white/72">
              {isZh
                ? '拖拽框选区域，松开鼠标后会直接复制到剪贴板。按 Esc 可取消。'
                : 'Drag to select a region. Releasing the mouse copies it to the clipboard. Press Esc to cancel.'}
            </p>
          </div>
        </div>

        <div className="mt-4 flex items-center gap-3 text-[11px] text-white/68">
          <span className="inline-flex items-center gap-1 rounded-full border border-white/12 px-3 py-1">
            <CornerDownLeft size={12} />
            {isZh ? '回车确认' : 'Enter to confirm'}
          </span>
          <span className="inline-flex items-center gap-1 rounded-full border border-white/12 px-3 py-1">
            <X size={12} />
            {isZh ? 'Esc 取消' : 'Esc to cancel'}
          </span>
        </div>
      </div>

      {selection && (
        <div
          className="pointer-events-none absolute rounded-[18px] border border-[#5de2d3] shadow-[0_0_0_1px_rgba(93,226,211,0.38),0_20px_60px_rgba(6,33,36,0.28)]"
          style={{
            left: selection.x,
            top: selection.y,
            width: selection.width,
            height: selection.height,
            background: 'linear-gradient(180deg, rgba(93,226,211,0.12), rgba(93,226,211,0.02))',
          }}
        >
          <div className="absolute -top-11 right-0 rounded-full border border-white/15 bg-black/65 px-3 py-1.5 text-[11px] text-white shadow-lg backdrop-blur-md">
            {Math.round(selection.width)} × {Math.round(selection.height)}
          </div>
          <div className="absolute left-2 top-2 h-3 w-3 rounded-full border border-white/60 bg-[#5de2d3]" />
          <div className="absolute bottom-2 right-2 h-3 w-3 rounded-full border border-white/60 bg-[#5de2d3]" />
        </div>
      )}
    </div>
  )
}
