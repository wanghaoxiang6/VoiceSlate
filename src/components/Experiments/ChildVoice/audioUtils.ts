export interface ChildSlotAudioArtifacts {
  pcmBase64: string
  wavBlob: Blob
  durationMs: number
}

export function createChildSlotAudioArtifacts(
  samples: Float32Array,
  sampleRate = 16_000
): ChildSlotAudioArtifacts {
  const pcmBuffer = float32ToPcm16(samples)
  const wavBuffer = encodeWav(samples, sampleRate)

  return {
    pcmBase64: arrayBufferToBase64(pcmBuffer),
    wavBlob: new Blob([wavBuffer], { type: 'audio/wav' }),
    durationMs: Math.round((samples.length / sampleRate) * 1000),
  }
}

export function resampleAudio(
  samples: Float32Array,
  sourceSampleRate: number,
  targetSampleRate = 16_000
): Float32Array {
  if (!samples.length || sourceSampleRate === targetSampleRate) {
    return samples
  }

  const ratio = sourceSampleRate / targetSampleRate
  const outputLength = Math.max(1, Math.round(samples.length / ratio))
  const output = new Float32Array(outputLength)

  for (let index = 0; index < outputLength; index += 1) {
    const position = index * ratio
    const leftIndex = Math.floor(position)
    const rightIndex = Math.min(leftIndex + 1, samples.length - 1)
    const interpolation = position - leftIndex
    output[index] =
      samples[leftIndex] * (1 - interpolation) +
      samples[rightIndex] * interpolation
  }

  return output
}

function encodeWav(samples: Float32Array, sampleRate: number): ArrayBuffer {
  const pcmBuffer = float32ToPcm16(samples)
  const headerSize = 44
  const wavBuffer = new ArrayBuffer(headerSize + pcmBuffer.byteLength)
  const view = new DataView(wavBuffer)

  writeAscii(view, 0, 'RIFF')
  view.setUint32(4, 36 + pcmBuffer.byteLength, true)
  writeAscii(view, 8, 'WAVE')
  writeAscii(view, 12, 'fmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, sampleRate, true)
  view.setUint32(28, sampleRate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  writeAscii(view, 36, 'data')
  view.setUint32(40, pcmBuffer.byteLength, true)

  new Uint8Array(wavBuffer, headerSize).set(new Uint8Array(pcmBuffer))
  return wavBuffer
}

function writeAscii(view: DataView, offset: number, value: string) {
  for (let index = 0; index < value.length; index += 1) {
    view.setUint8(offset + index, value.charCodeAt(index))
  }
}

function float32ToPcm16(samples: Float32Array): ArrayBuffer {
  const buffer = new ArrayBuffer(samples.length * 2)
  const view = new DataView(buffer)

  for (let index = 0; index < samples.length; index += 1) {
    const sample = Math.max(-1, Math.min(1, samples[index]))
    const pcmValue = sample < 0 ? sample * 0x8000 : sample * 0x7fff
    view.setInt16(index * 2, pcmValue, true)
  }

  return buffer
}

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer)
  const chunkSize = 0x8000
  let binary = ''

  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const chunk = bytes.subarray(offset, offset + chunkSize)
    binary += String.fromCharCode(...chunk)
  }

  return window.btoa(binary)
}
