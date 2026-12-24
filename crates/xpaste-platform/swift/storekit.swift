// 只处理 StoreKit 对象和已验证交易，商品标识、权益规则由调用方提供。
import Foundation
import StoreKit

public typealias StoreReceiver = @convention(c) (UnsafePointer<CChar>) -> Int32

@MainActor private final class StoreBridge {
    static let shared = StoreBridge()
    private var receive: StoreReceiver?
    private var ids: [String] = []
    private var products: [String: Product] = [:]
    private var region: String?
    private var revision = 0
    private var catalogRevision = 0

    // 回调返回前 Rust 已复制数据并应用权益。只在交付成功后完成交易。
    @discardableResult private func send(_ message: [String: Any]) -> Bool {
        guard let receive, let data = try? JSONSerialization.data(withJSONObject: message),
              let text = String(data: data, encoding: .utf8) else { return false }
        return text.withCString { receive($0) == 1 }
    }

    func start(_ identifiers: [String], _ callback: @escaping StoreReceiver) {
        guard receive == nil else { return }
        ids = identifiers
        receive = callback
        Task {
            for await result in Transaction.updates {
                if case .verified(let transaction) = result {
                    await deliver(transaction)
                } else {
                    invalidate()
                }
            }
        }
        Task {
            for await _ in Storefront.updates {
                invalidate()
                products.removeAll()
                send(["event": "catalog", "products": []])
                retry()
            }
        }
        retry()
    }

    private func invalidate() {
        revision += 1
        send(["event": "invalid"])
    }

    func retry() {
        Task { await reconcile() }
        Task { await reload() }
    }

    // 先枚举未交付的购买，防止快照尚未同步时再次开放购买。
    private func reconcile() async {
        let current = revision
        var pending: [Transaction] = []
        for await result in Transaction.unfinished {
            guard current == revision else { return }
            guard case .verified(let t) = result else { invalidate(); return }
            if ids.contains(t.productID), t.productType == .nonConsumable {
                pending.append(t)
            }
        }
        guard current == revision, await refresh(expect: pending) else { return }
        for t in pending { await t.finish() }
    }

    func reload() async {
        catalogRevision += 1
        let request = catalogRevision
        let country = await Storefront.current?.countryCode
        let list = (try? await Product.products(for: ids)) ?? []
        guard request == catalogRevision else { return }
        region = country
        products.removeAll()
        for product in list where product.type == .nonConsumable && ids.contains(product.id) {
            products[product.id] = product
        }
        let rows: [[String: Any]] = products.values.map {
            ["id": $0.id, "price": $0.displayPrice, "free": $0.price == 0]
        }
        send(["event": "catalog", "products": rows, "region": country ?? ""])
    }

    // 异步枚举可能与退款、恢复、购买重叠。发生变化时仅最新查询可提交快照。
    private func refresh(expect: [Transaction] = []) async -> Bool {
        revision += 1
        let current = revision
        var rows: [[String: Any]] = []
        var found = Set<String>()
        for await result in Transaction.currentEntitlements {
            guard current == revision else { return false }
            guard case .verified(let t) = result else { invalidate(); return false }
            guard t.productType == .nonConsumable, t.revocationDate == nil, !t.isUpgraded else { continue }
            rows.append(["id": t.productID, "purchased": Int64(t.originalPurchaseDate.timeIntervalSince1970)])
            found.insert(t.productID)
        }
        guard current == revision else { return false }
        guard expect.allSatisfy({ found.contains($0.productID) == ($0.revocationDate == nil) }) else {
            invalidate()
            return false
        }
        return send(["event": "rights", "transactions": rows])
    }

    @discardableResult private func deliver(_ t: Transaction) async -> Bool {
        guard ids.contains(t.productID), t.productType == .nonConsumable else {
            _ = await refresh()
            return false
        }
        guard await refresh(expect: [t]) else { return false }
        await t.finish()
        return t.revocationDate == nil
    }

    // 空标识只用于用户主动点击的“恢复购买”。启动查询不触发账户同步弹窗。
    func perform(_ id: String, free: Bool) async {
        var outcome = "failed"
        defer { send(["event": "finished", "outcome": outcome]) }
        do {
            if id.isEmpty {
                try await AppStore.sync()
                if await refresh() { outcome = "ok" }
                return
            }
            let country = await Storefront.current?.countryCode
            guard country == region, let product = products[id], (product.price == 0) == free else {
                outcome = "unavailable"
                await reload()
                return
            }
            switch try await product.purchase() {
            case .success(.verified(let t)):
                if t.productID == id, await deliver(t) { outcome = "ok" }
            case .success(.unverified): invalidate()
            case .pending: outcome = "pending"
            case .userCancelled: outcome = "cancelled"
            @unknown default: break
            }
        } catch StoreKitError.userCancelled {
            outcome = "cancelled"
        } catch {
            outcome = "failed"
        }
    }
}

@_cdecl("xp_store_start")
public func storeStart(_ identifiers: UnsafePointer<CChar>, _ receiver: @escaping StoreReceiver) {
    let ids = String(cString: identifiers).components(separatedBy: "\n")
    Task { @MainActor in StoreBridge.shared.start(ids, receiver) }
}

@_cdecl("xp_store_reload")
public func storeReload() {
    Task { @MainActor in StoreBridge.shared.retry() }
}

@_cdecl("xp_store_perform")
public func storePerform(_ identifier: UnsafePointer<CChar>, _ free: Int32) {
    let id = String(cString: identifier)
    Task { @MainActor in await StoreBridge.shared.perform(id, free: free != 0) }
}
