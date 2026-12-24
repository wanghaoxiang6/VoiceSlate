import { type MouseEvent, type PointerEvent } from 'react'

import {
  PET_STATE_ROWS,
  type ChildPetConfig,
  type PetAnimationState,
} from './petCatalog'

export function PetSprite({
  pet,
  state,
  onInteract,
  onContextMenu,
  onDragStart,
  onDragMove,
  onDragEnd,
}: {
  pet: ChildPetConfig
  state: PetAnimationState
  onInteract: () => void
  onContextMenu: (event: MouseEvent) => void
  onDragStart: (event: PointerEvent) => void
  onDragMove: (event: PointerEvent) => void
  onDragEnd: (event: PointerEvent) => void
}) {
  const frame = 0
  const row = PET_STATE_ROWS[state]
  const backgroundSize = `${pet.cols * pet.frameWidth}px ${
    pet.rows * pet.frameHeight
  }px`
  const backgroundPosition = `-${frame * pet.frameWidth}px -${
    row * pet.frameHeight
  }px`

  return (
    <button
      type="button"
      aria-label={`和 ${pet.displayName} 说话`}
      title="点击或按 F9 说话，右键换宠物"
      onClick={(event) => {
        if (event.detail === 0) onInteract()
      }}
      onContextMenu={onContextMenu}
      onPointerDown={onDragStart}
      onPointerMove={onDragMove}
      onPointerUp={onDragEnd}
      className="group relative h-[248px] w-[232px] cursor-pointer overflow-visible border-0 bg-transparent p-0 outline-none"
    >
      <span
        className="absolute left-1/2 top-1/2 block origin-center -translate-x-1/2 -translate-y-1/2 transition-transform duration-200 group-hover:scale-[1.04]"
        style={{
          width: pet.frameWidth,
          height: pet.frameHeight,
          transform: 'translate(-50%, -50%) scale(0.96)',
          backgroundImage: `url(${pet.spritesheetUrl})`,
          backgroundRepeat: 'no-repeat',
          backgroundSize,
          backgroundPosition,
          imageRendering: 'auto',
        }}
      />
    </button>
  )
}
