import { useEffect } from 'react'
import { useAppStore } from '../stores/appStore'
import type { Theme } from '../stores/appStore'

export function useTheme() {
  const theme = useAppStore((s) => s.config.theme)

  useEffect(() => {
    const root = document.documentElement
    const isLocalPreview =
      import.meta.env.DEV &&
      (window.location.hostname === '127.0.0.1' || window.location.hostname === 'localhost')

    function applyTheme(t: Theme) {
      if (isLocalPreview) {
        root.classList.add('dark')
        return
      }

      if (t === 'dark') {
        root.classList.add('dark')
      } else if (t === 'light') {
        root.classList.remove('dark')
      } else {
        // system
        const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches
        root.classList.toggle('dark', prefersDark)
      }
    }

    applyTheme(theme)

    if (!isLocalPreview && theme === 'system') {
      const mq = window.matchMedia('(prefers-color-scheme: dark)')
      const handler = (e: MediaQueryListEvent) => {
        root.classList.toggle('dark', e.matches)
      }
      mq.addEventListener('change', handler)
      return () => mq.removeEventListener('change', handler)
    }
  }, [theme])

  return theme
}
