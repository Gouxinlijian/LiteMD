import Combine
import Foundation

/// ObservableObject-backed local state for views that compile without
/// SwiftUI's macro plugin (the CommandLineTools SDK ships no `SwiftUIMacros`).
final class LocalState<Value>: ObservableObject {
    @Published var value: Value

    init(_ value: Value) {
        self.value = value
    }
}
