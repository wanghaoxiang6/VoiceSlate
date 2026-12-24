import { motion } from 'framer-motion'

interface Props {
  checked: boolean
  onChange: (checked: boolean) => void
  label?: string
}

export function Toggle({ checked, onChange, label }: Props) {
  return (
    <label className="flex items-center gap-2.5 cursor-pointer">
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
        className="ui-toggle-track relative h-[26px] w-[44px] border-none cursor-pointer"
        data-checked={checked}
      >
        <motion.div
          className="ui-toggle-knob absolute top-[2px] h-[22px] w-[22px]"
          data-checked={checked}
          animate={{ left: checked ? 20 : 2 }}
          transition={{ type: 'spring', stiffness: 400, damping: 28 }}
        />
      </button>
      {label && <span className="text-[13px] text-text-primary">{label}</span>}
    </label>
  )
}
