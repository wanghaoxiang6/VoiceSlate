import { CHILD_PETS, type ChildPetConfig } from './petCatalog'

export function PetPicker({
  selectedSlug,
  onSelect,
  onClose,
}: {
  selectedSlug: string
  onSelect: (pet: ChildPetConfig) => void
  onClose: () => void
}) {
  return (
    <div className="pointer-events-auto absolute inset-x-4 bottom-4 rounded-[24px] border border-[#dbe4f0] bg-[#fffaf0] p-3 text-[#19324a]">
      <div className="mb-2 flex items-center justify-between gap-3">
        <div>
          <div className="text-[13px] font-black">选择小伙伴</div>
          <div className="text-[11px] text-[#61728a]">第一版内置 5 个 Petdex 精选宠物</div>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded-full border border-[#d5dfeb] bg-white px-3 py-1 text-[12px] font-bold text-[#334155] hover:bg-[#eef5ff]"
        >
          收起
        </button>
      </div>

      <div className="grid grid-cols-5 gap-2">
        {CHILD_PETS.map((pet) => {
          const selected = pet.slug === selectedSlug
          return (
            <button
              key={pet.slug}
              type="button"
              onClick={() => onSelect(pet)}
              className={`rounded-[18px] border p-2 text-left transition ${
                selected
                  ? 'border-[#2f7df6] bg-[#e8f1ff]'
                  : 'border-[#e3ebf5] bg-white hover:border-[#9ec5ff]'
              }`}
              title={pet.description}
            >
              <div
                className="mx-auto h-10 w-10 rounded-full bg-center bg-no-repeat"
                style={{
                  backgroundImage: `url(${pet.spritesheetUrl})`,
                  backgroundSize: `${pet.cols * 38}px ${pet.rows * 41}px`,
                  backgroundPosition: '0 0',
                }}
              />
              <div className="mt-1 truncate text-center text-[11px] font-extrabold">
                {pet.displayName}
              </div>
            </button>
          )
        })}
      </div>
    </div>
  )
}
