import { describe, expect, it } from 'vitest'
import en from './locales/en.json'
import zh from './locales/zh.json'

describe('i18n locales', () => {
  it('includes the Settings STT connection failure copy', () => {
    expect(en.settings.connectionFailedConfig).toBe('Connection failed, please check your config')
    expect(zh.settings.connectionFailedConfig).toBe('连接失败，请检查配置')
    expect(en.settings.volcengineCredentialHint).toContain('OpenSpeech ASR credentials')
    expect(zh.settings.volcengineCredentialHint).toContain('OpenSpeech ASR 凭证')
    expect(en.settings.volcengineCredentialHelp).toContain('AI Polish key cannot be reused')
    expect(zh.settings.volcengineCredentialHelp).toContain('AI 润色的 Key 不能直接复用')
    expect(en.settings.volcengineNetworkHelp).toContain('openspeech.bytedance.com')
    expect(zh.settings.volcengineNetworkHelp).toContain('openspeech.bytedance.com')
  })
})
