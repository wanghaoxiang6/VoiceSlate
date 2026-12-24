import { Home, Settings, History, Crown, CircleUser } from 'lucide-react'
import { motion } from 'framer-motion'
import { useTranslation } from 'react-i18next'
import { spring } from '../../lib/animations'
import { useRoute, type Route } from '../../lib/router'
import { useAppStore } from '../../stores/appStore'
import { AccessibilityBanner } from './AccessibilityBanner'

const baseNavItems: { id: Route; labelKey: string; icon: typeof Home }[] = [
  { id: 'home', labelKey: 'nav.home', icon: Home },
  { id: 'settings', labelKey: 'nav.settings', icon: Settings },
  { id: 'history', labelKey: 'nav.history', icon: History },
]

interface Props {
  children: React.ReactNode
}

export function MainLayout({ children }: Props) {
  const { route, navigate } = useRoute()
  const { t } = useTranslation()
  const quickAnswer = useAppStore((s) => s.quickAnswer)
  const setQuickAnswer = useAppStore((s) => s.setQuickAnswer)

  return (
    <div className="w-full h-full flex bg-bg-primary text-text-primary">
      <aside className="w-[208px] flex flex-col border-r border-border jelly-surface-flat shrink-0">
        <div className="px-5 pt-5 pb-4" data-tauri-drag-region>
          <h1 className="text-[15px] font-semibold tracking-tight">{t('app.name')}</h1>
          <p className="text-[11px] text-text-tertiary mt-0.5">{t('app.tagline')}</p>
        </div>

        <nav className="flex-1 px-3 space-y-0.5 relative" aria-label="Main navigation">
          {baseNavItems.map(({ id, labelKey, icon: Icon }) => {
            const active = route === id
            const label = t(labelKey)
            return (
              <motion.button
                key={id}
                onClick={() => navigate(id)}
                whileHover={{ y: -1 }}
                whileTap={{ y: 0 }}
                transition={spring.jellyGentle}
                aria-label={label}
                aria-current={active ? 'page' : undefined}
                className={`flex items-center gap-2.5 w-full px-3 py-2 text-[13px] rounded-[8px] transition-colors bg-transparent border-none cursor-pointer text-left relative ${
                  active
                    ? 'text-text-primary font-medium'
                    : 'text-text-secondary hover:text-text-primary'
                }`}
              >
                {active && (
                  <motion.div
                    layoutId="nav-indicator"
                    className="absolute inset-0 jelly-nav-active"
                    transition={spring.jellyGentle}
                  />
                )}
                <span className="relative z-10 flex items-center gap-2.5">
                  <Icon size={16} />
                  {label}
                </span>
              </motion.button>
            )
          })}

          <NavButton
            active={route === 'upgrade'}
            icon={Crown}
            label="BYOK Guide"
            onClick={() => navigate('upgrade')}
          />
        </nav>

        <div className="px-3 pb-3 mt-auto border-t border-border pt-3">
          <NavButton
            active={route === 'account'}
            icon={CircleUser}
            label="Local Edition"
            onClick={() => navigate('account')}
          />
        </div>
      </aside>

      <main className="flex-1 min-w-0 flex flex-col">
        <AccessibilityBanner />
        <div className="flex-1 overflow-y-auto">{children}</div>
        {quickAnswer && (
          <div className="fixed right-6 bottom-6 z-50 w-[420px] max-w-[calc(100vw-48px)] rounded-[18px] border border-border bg-bg-primary/95 backdrop-blur-xl shadow-2xl p-4 space-y-3">
            <div className="flex items-start justify-between gap-3">
              <div>
                <p className="text-[12px] uppercase tracking-wider text-text-tertiary">Quick Ask</p>
                <p className="text-[13px] text-text-secondary mt-1">{quickAnswer.question}</p>
              </div>
              <button
                onClick={() => setQuickAnswer(null)}
                className="px-2 py-1 text-[12px] text-text-secondary hover:text-text-primary bg-transparent border-none cursor-pointer"
              >
                Close
              </button>
            </div>
            <div className="rounded-[14px] bg-bg-secondary/70 border border-border p-3 text-[13px] leading-relaxed whitespace-pre-wrap">
              {quickAnswer.answer}
            </div>
          </div>
        )}
      </main>
    </div>
  )
}

function NavButton({
  active,
  icon: Icon,
  label,
  onClick,
}: {
  active: boolean
  icon: typeof Home
  label: string
  onClick: () => void
}) {
  return (
    <motion.button
      onClick={onClick}
      whileHover={{ y: -1 }}
      whileTap={{ y: 0 }}
      transition={spring.jellyGentle}
      className={`flex items-center gap-2.5 w-full px-3 py-2 text-[13px] rounded-[8px] transition-colors bg-transparent border-none cursor-pointer text-left relative ${
        active ? 'text-text-primary font-medium' : 'text-text-secondary hover:text-text-primary'
      }`}
    >
      {active && (
        <motion.div
          layoutId="nav-indicator"
          className="absolute inset-0 jelly-nav-active"
          transition={spring.jellyGentle}
        />
      )}
      <span className="relative z-10 flex items-center gap-2.5">
        <Icon size={16} />
        {label}
      </span>
    </motion.button>
  )
}
