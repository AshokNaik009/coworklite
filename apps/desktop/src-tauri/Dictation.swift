import AVFoundation
import Foundation
import Speech

// A single short utterance. Never write audio to disk or fall back to a server.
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
