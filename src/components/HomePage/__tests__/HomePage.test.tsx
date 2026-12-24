import React from 'react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { useAppStore, type AppConfig } from '../../../stores/appStore'

vi.mock('framer-motion', () => ({
  motion: {
    div: ({ children, ...props }: React.HTMLAttributes<HTMLDivElement>) => (
      <div {...props}>{children}</div>
    ),
  },
}))

const getConfigMock = vi.fn()
const updateConfigMock = vi.fn()

vi.mock('../../../lib/tauri', () => ({
  captureScreenshot: vi.fn().mockResolvedValue(undefined),
  getConfig: () => getConfigMock(),
  isTauriRuntime: () => true,
  runTextCommand: vi.fn().mockResolvedValue(undefined),
  updateConfig: (config: AppConfig) => updateConfigMock(config),
}))

import { HomePage } from '../index'

function resetStore() {
  useAppStore.setState(useAppStore.getInitialState())
}

describe('HomePage config persistence', () => {
  beforeEach(() => {
    resetStore()
    getConfigMock.mockReset()
    updateConfigMock.mockReset()
  })

  afterEach(() => {
    cleanup()
  })

  it('preserves the latest desktop config when saving automatic routing', async () => {
    const latestConfig = {
      ...useAppStore.getState().config,
      stt_provider: 'volcengine-standard',
      stt_api_key: 'real-stt-key',
      llm_api_key: 'real-llm-key',
      audio_input_device: '麦克风 (Blue Snowball)',
      hotkey: 'AltRight',
      auto_intent_enabled: false,
    } satisfies AppConfig

    getConfigMock.mockResolvedValue(latestConfig)
    updateConfigMock.mockResolvedValue(undefined)

    render(<HomePage />)
    fireEvent.click(screen.getByRole('switch'))

    await waitFor(() => expect(updateConfigMock).toHaveBeenCalledTimes(1))
    expect(updateConfigMock).toHaveBeenCalledWith({
      ...latestConfig,
      auto_intent_enabled: true,
    })
  })
})
