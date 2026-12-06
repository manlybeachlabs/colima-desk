import SwiftUI

extension EnvironmentValues {
    /// The page shows in an item's own window (Open in New Window, parity C11): it draws only its detail column, no list.
    @Entry public var detailWindow: Bool = false
}
