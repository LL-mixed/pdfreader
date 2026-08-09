import Foundation
import NaturalLanguage
import Translation

private struct TranslationRequest: Decodable {
    let text: String
    let targetLanguage: String

    enum CodingKeys: String, CodingKey {
        case text
        case targetLanguage = "target_language"
    }
}

private struct TranslationResponse: Encodable {
    let translation: String
    let sourceLanguage: String
    let targetLanguage: String

    enum CodingKeys: String, CodingKey {
        case translation
        case sourceLanguage = "source_language"
        case targetLanguage = "target_language"
    }
}

private struct ErrorDetail: Encodable {
    let kind: String
    let message: String
    let suggestion: String?
}

private struct ErrorResponse: Encodable {
    let error: ErrorDetail
}

private enum HelperError: Error {
    case invalidRequest(String)
    case unavailable(String, String)
    case failed(String)
}

@main
private struct TranslationHelper {
    static func main() async {
        do {
            let response = try await translateRequest()
            try writeJSON(response)
        } catch let error as HelperError {
            writeError(error)
            Foundation.exit(EXIT_FAILURE)
        } catch {
            writeError(.failed(error.localizedDescription))
            Foundation.exit(EXIT_FAILURE)
        }
    }

    private static func translateRequest() async throws -> TranslationResponse {
        let input = FileHandle.standardInput.readDataToEndOfFile()
        let request: TranslationRequest
        do {
            request = try JSONDecoder().decode(TranslationRequest.self, from: input)
        } catch {
            throw HelperError.invalidRequest("invalid translation request")
        }

        let text = request.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else {
            throw HelperError.invalidRequest("selected text is empty")
        }
        guard #available(macOS 26.0, *) else {
            throw HelperError.unavailable(
                "system translation requires macOS 26 or later",
                "provide a translation manually"
            )
        }

        let sourceIdentifier = detectedLanguage(for: text)
        if sourceIdentifier.hasPrefix("zh") {
            return TranslationResponse(
                translation: text,
                sourceLanguage: sourceIdentifier,
                targetLanguage: request.targetLanguage
            )
        }

        let source = Locale.Language(identifier: sourceIdentifier)
        let target = Locale.Language(identifier: request.targetLanguage)
        let status = await LanguageAvailability().status(from: source, to: target)
        switch status {
        case .installed:
            break
        case .supported:
            throw HelperError.unavailable(
                "the \(sourceIdentifier) to \(request.targetLanguage) language pack is not installed",
                "open System Settings, install the Translation languages, then retry"
            )
        case .unsupported:
            throw HelperError.unavailable(
                "the system does not support \(sourceIdentifier) to \(request.targetLanguage)",
                "provide a translation manually"
            )
        @unknown default:
            throw HelperError.unavailable(
                "the language availability is unknown",
                "retry after updating macOS"
            )
        }

        let session = TranslationSession(installedSource: source, target: target)
        do {
            let response = try await session.translate(text)
            return TranslationResponse(
                translation: response.targetText,
                sourceLanguage: sourceIdentifier,
                targetLanguage: request.targetLanguage
            )
        } catch {
            throw HelperError.failed(error.localizedDescription)
        }
    }

    private static func detectedLanguage(for text: String) -> String {
        let isEnglishVocabulary = text.unicodeScalars.allSatisfy { scalar in
            scalar.isASCII &&
                (CharacterSet.alphanumerics.contains(scalar) ||
                    CharacterSet.whitespacesAndNewlines.contains(scalar) ||
                    CharacterSet.punctuationCharacters.contains(scalar))
        }
        if isEnglishVocabulary {
            return "en"
        }
        let recognizer = NLLanguageRecognizer()
        recognizer.processString(text)
        return recognizer.dominantLanguage?.rawValue ?? "en"
    }

    private static func writeJSON<T: Encodable>(_ value: T) throws {
        let data = try JSONEncoder().encode(value)
        FileHandle.standardOutput.write(data)
    }

    private static func writeError(_ error: HelperError) {
        let detail: ErrorDetail
        switch error {
        case let .invalidRequest(message):
            detail = ErrorDetail(kind: "invalid_request", message: message, suggestion: nil)
        case let .unavailable(message, suggestion):
            detail = ErrorDetail(kind: "unavailable", message: message, suggestion: suggestion)
        case let .failed(message):
            detail = ErrorDetail(kind: "failed", message: message, suggestion: "retry the translation")
        }
        if let data = try? JSONEncoder().encode(ErrorResponse(error: detail)) {
            FileHandle.standardOutput.write(data)
        }
    }
}
