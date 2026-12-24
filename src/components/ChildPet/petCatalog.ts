export type PetAnimationState =
  | 'idle'
  | 'wave'
  | 'run'
  | 'failed'
  | 'review'
  | 'jump'
  | 'extra1'
  | 'extra2'

export interface ChildPetConfig {
  slug: string
  displayName: string
  description: string
  spritesheetUrl: string
  frameWidth: number
  frameHeight: number
  rows: number
  cols: number
  attribution: {
    source: string
    sourceUrl: string
    licenseNote: string
  }
}

export const PETDEX_FRAME = {
  frameWidth: 192,
  frameHeight: 208,
  rows: 9,
  cols: 8,
}

export const PET_STATE_ROWS: Record<PetAnimationState, number> = {
  idle: 0,
  wave: 1,
  run: 2,
  failed: 3,
  review: 4,
  jump: 5,
  extra1: 6,
  extra2: 7,
}

const attribution = {
  source: 'awesome-codex-pet',
  sourceUrl: 'https://github.com/legeling/awesome-codex-pet',
  licenseNote:
    'Prototype asset bundled from a community Codex pet gallery; review licensing before commercial release.',
}

export const CHILD_PETS: ChildPetConfig[] = [
  {
    slug: 'night-neko--netizenxuan',
    displayName: 'Night Neko',
    description: '白色小猫恶魔，像素感更强，适合做桌宠主形象。',
    spritesheetUrl: '/pets/codex-community/night-neko--netizenxuan/spritesheet.webp',
    ...PETDEX_FRAME,
    attribution,
  },
  {
    slug: 'fleta--natewanggg',
    displayName: 'Fleta',
    description: '银白小猫，圆脸大眼，比较温和可爱。',
    spritesheetUrl: '/pets/codex-community/fleta--natewanggg/spritesheet.webp',
    ...PETDEX_FRAME,
    attribution,
  },
  {
    slug: 'becky--natewanggg',
    displayName: 'Becky',
    description: '灰色虎斑小猫，桌面上识别度比较高。',
    spritesheetUrl: '/pets/codex-community/becky--natewanggg/spritesheet.webp',
    ...PETDEX_FRAME,
    attribution,
  },
  {
    slug: 'paimon--lingxiaotian',
    displayName: 'Paimon',
    description: '小小漂浮伙伴，适合做“陪孩子说话”的感觉。',
    spritesheetUrl: '/pets/codex-community/paimon--lingxiaotian/spritesheet.webp',
    ...PETDEX_FRAME,
    attribution,
  },
  {
    slug: 'frieren--lingxiaotian',
    displayName: 'Frieren',
    description: '安静的小法师伙伴，适合做耐心解释。',
    spritesheetUrl: '/pets/codex-community/frieren--lingxiaotian/spritesheet.webp',
    ...PETDEX_FRAME,
    attribution,
  },
]

export const DEFAULT_CHILD_PET = CHILD_PETS[0]
export const CHILD_PET_STORAGE_KEY = 'child_pet_selected_slug'

export function findChildPet(slug: string | null | undefined) {
  return CHILD_PETS.find((pet) => pet.slug === slug) ?? DEFAULT_CHILD_PET
}
