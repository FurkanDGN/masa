import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

@main struct MasaWidgets: WidgetBundle {
    var body: some Widget { MasaIsland() }
}

struct MasaIsland: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: MasaAttributes.self) { context in
            Tables(state: context.state).padding()
        } dynamicIsland: { context in
            let state = context.state
            return DynamicIsland {
                DynamicIslandExpandedRegion(.bottom) { Tables(state: state) }
            } compactLeading: {
                Dots(state: state)
            } compactTrailing: {
                Count(state: state)
            } minimal: {
                Count(state: state)
            }
        }
    }
}

struct Dots: View {
    let state: MasaAttributes.ContentState
    var body: some View {
        HStack(spacing: 3) {
            ForEach(state.rows.prefix(3), id: \.job) { row in
                Circle().fill(color(row.color)).frame(width: 7, height: 7)
            }
        }
        .padding(.leading, 2)
        .accessibilityLabel(state.summary)
    }
}

struct Count: View {
    let state: MasaAttributes.ContentState
    var body: some View {
        HStack(spacing: 4) {
            if state.working + state.waiting == 0 { Image(systemName: "checkmark").foregroundStyle(.white) }
            if state.working > 0 { Text("\(state.working)").foregroundStyle(.white) }
            if state.waiting > 0 {
                Text("\(state.waiting)")
                    .foregroundStyle(.black)
                    .padding(.horizontal, 5)
                    .background(Capsule().fill(.yellow))
            }
        }
        .font(.caption.weight(.semibold).monospacedDigit())
    }
}

struct Tables: View {
    let state: MasaAttributes.ContentState
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if state.rows.isEmpty && state.question == nil {
                Text(state.summary).font(.system(size: 16, weight: .medium)).foregroundStyle(.white)
            }
            if let question = state.question {
                Ask(question: question)
            }
            ForEach(state.rows.filter { $0.job != state.question?.job }.prefix(3), id: \.job) { row in
                Button(intent: Press("ac", job: row.job)) {
                    HStack(spacing: 8) {
                        Circle().fill(color(row.color)).frame(width: 7, height: 7)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(row.title).font(.system(size: 16, weight: .semibold)).foregroundStyle(.white)
                            Text(row.line).font(.system(size: 14)).foregroundStyle(.secondary)
                        }
                        .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct Ask: View {
    let question: MasaAttributes.ContentState.Question
    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Button(intent: Press("ac", job: question.job)) {
                Text(question.title).font(.system(size: 15, weight: .medium)).foregroundStyle(.yellow).lineLimit(1)
            }
            .buttonStyle(.plain)
            Text(question.text).font(.system(size: 18, weight: .medium)).foregroundStyle(.white).lineLimit(3)
            if !question.action.isEmpty {
                Text(question.action).font(.system(size: 14, design: .monospaced)).foregroundStyle(.secondary).lineLimit(4)
            }
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) { choices(whole: true) }
                VStack(spacing: 8) { choices(whole: false) }
            }
            .padding(.top, 6)
        }
    }
}

extension Ask {
    /// `whole` keeps a label on one line, so that a row too narrow for it is not taken.
    func choices(whole: Bool) -> some View {
        ForEach(Array(question.choices.enumerated()), id: \.offset) { index, choice in
            Button(
                intent: Press(question.kind, job: question.job, value: choice, token: question.token)
            ) {
                Text(choice)
                    .font(.system(size: 17, weight: .semibold))
                    .lineLimit(whole ? 1 : 2)
                    .fixedSize(horizontal: whole, vertical: false)
                    .padding(.horizontal, 14)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .foregroundStyle(index == 0 ? .black : .white)
                    .background(
                        RoundedRectangle(cornerRadius: 12)
                            .fill(index == 0 ? AnyShapeStyle(.orange) : AnyShapeStyle(.white.opacity(0.16))))
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
    }
}

func color(_ hex: String) -> Color {
    let value = Int(hex, radix: 16) ?? 0xFFFFFF
    let part = { (shift: Int) in Double((value >> shift) & 0xFF) / 255 }
    return Color(red: part(16), green: part(8), blue: part(0))
}
