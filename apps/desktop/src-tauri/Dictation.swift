import AVFoundation
import Foundation
import Speech

// One recording. Never write audio to disk or fall back to a server.
// "record" sends the sound itself to standard output, for Whisper to read.
if CommandLine.arguments.contains("record") {
    record()
    dispatchMain()
}
let locale = CommandLine.arguments.last == "ar-AE" ? "ar-AE" : "en-US"
guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: locale)),
      recognizer.supportsOnDeviceRecognition else { exit(2) }
if CommandLine.arguments.contains("--check") { exit(0) }
let engine = AVAudioEngine()
let request = SFSpeechAudioBufferRecognitionRequest()
request.requiresOnDeviceRecognition = true
request.shouldReportPartialResults = false
var task: SFSpeechRecognitionTask?
var finishing = false

func finish() {
    if finishing { return }
    finishing = true
    guard engine.isRunning else { exit(5) }
    engine.stop()
    engine.inputNode.removeTap(onBus: 0)
    request.endAudio()
    DispatchQueue.main.asyncAfter(deadline: .now() + 8) { exit(5) }
}

func begin() {
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    guard format.sampleRate > 0, format.channelCount > 0 else { exit(4) }
    task = recognizer.recognitionTask(with: request) { result, error in
        if let result = result, result.isFinal {
            let text = result.bestTranscription.formattedString
            guard !text.isEmpty else { exit(5) }
            FileHandle.standardOutput.write(Data(text.utf8))
            exit(0)
        }
        if error != nil { exit(5) }
    }
    input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
        request.append(buffer)
    }
    do { try engine.start() } catch { exit(4) }
    DispatchQueue.main.asyncAfter(deadline: .now() + 45) { finish() }
}

DispatchQueue.global().async {
    let line = readLine()
    DispatchQueue.main.async {
        if line == "finish" { finish() } else { exit(6) }
    }
}
SFSpeechRecognizer.requestAuthorization { status in
    guard status == .authorized else { exit(3) }
    AVCaptureDevice.requestAccess(for: .audio) { allowed in
        guard allowed else { exit(3) }
        DispatchQueue.main.async { begin() }
    }
}
dispatchMain()

/// 16 kHz mono WAV, the only format whisper.cpp needs.
func record() {
    let engine = AVAudioEngine()
    var samples = Data()
    let lock = NSLock()
    func finish() {
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        lock.lock()
        let sound = samples
        lock.unlock()
        guard sound.count > 16000 else { exit(5) }
        func bytes<T: FixedWidthInteger>(_ value: T) -> Data {
            withUnsafeBytes(of: value.littleEndian) { Data($0) }
        }
        var file = Data("RIFF".utf8) + bytes(UInt32(36 + sound.count)) + Data("WAVEfmt ".utf8)
        file += bytes(UInt32(16)) + bytes(UInt16(1)) + bytes(UInt16(1))
        file += bytes(UInt32(16000)) + bytes(UInt32(32000)) + bytes(UInt16(2)) + bytes(UInt16(16))
        file += Data("data".utf8) + bytes(UInt32(sound.count)) + sound
        FileHandle.standardOutput.write(file)
        exit(0)
    }
    DispatchQueue.global().async {
        let line = readLine()
        DispatchQueue.main.async {
            if line == "finish" { finish() } else { exit(6) }
        }
    }
    AVCaptureDevice.requestAccess(for: .audio) { allowed in
        guard allowed else { exit(3) }
        DispatchQueue.main.async {
            let input = engine.inputNode
            let format = input.outputFormat(forBus: 0)
            guard format.sampleRate > 0, format.channelCount > 0,
                  let target = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16000,
                                             channels: 1, interleaved: true),
                  let converter = AVAudioConverter(from: format, to: target) else { exit(4) }
            input.installTap(onBus: 0, bufferSize: 4096, format: format) { buffer, _ in
                let room = AVAudioFrameCount(Double(buffer.frameLength) * 16000 / format.sampleRate) + 64
                guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: room) else { return }
                var used = false
                converter.convert(to: out, error: nil) { _, status in
                    status.pointee = used ? .noDataNow : .haveData
                    used = true
                    return buffer
                }
                guard let sound = out.int16ChannelData else { return }
                lock.lock()
                samples.append(UnsafeBufferPointer(start: sound[0], count: Int(out.frameLength)))
                lock.unlock()
            }
            do { try engine.start() } catch { exit(4) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 300) { finish() }
        }
    }
}
