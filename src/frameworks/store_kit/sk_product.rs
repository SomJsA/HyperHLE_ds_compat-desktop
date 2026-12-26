/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! StoreKit product/request stubs for the delisted Dead Space IAPs.

use crate::frameworks::foundation::{ns_string, NSInteger, NSUInteger};
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, retain, ClassExports, HostObject,
    NSZonePtr,
};
use crate::Environment;
use super::{pc_offline_preview, schedule_preview_callback};

#[derive(Default)]
struct SKProductHostObject {
    product_identifier: id,
    localized_title: id,
    localized_description: id,
    price: id,
}
impl HostObject for SKProductHostObject {}

#[derive(Default)]
struct SKProductsRequestHostObject {
    delegate: id,
    product_identifiers: id,
    preview: PreviewRequest,
}
impl HostObject for SKProductsRequestHostObject {}

#[derive(Default, PartialEq, Eq)]
enum PreviewRequest {
    #[default]
    Idle,
    Pending,
    Delivering,
    Cancelled,
}

impl PreviewRequest {
    fn start(&mut self) -> bool {
        if *self != Self::Idle {
            return false;
        }
        *self = Self::Pending;
        true
    }

    fn begin_delivery(&mut self) -> bool {
        if *self == Self::Pending {
            *self = Self::Delivering;
            true
        } else {
            *self = Self::Idle;
            false
        }
    }

    fn end_delivery(&mut self) -> bool {
        std::mem::take(self) == Self::Delivering
    }
}

#[derive(Default)]
struct SKProductsResponseHostObject {
    products: id,
    invalid_product_identifiers: id,
}
impl HostObject for SKProductsResponseHostObject {}

fn fake_products_enabled() -> bool {
    std::env::var_os("TOUCHHLE_DS_FAKE_MTX").is_some()
        || std::env::var_os("TOUCHHLE_DS_FAKE_MTX_AUTO").is_some()
}

fn make_fake_product(
    env: &mut Environment,
    product_identifier: &'static str,
    title: &'static str,
    description: &'static str,
    price: f64,
) -> id {
    let product: id = msg_class![env; SKProduct alloc];
    let product: id = msg![env; product init];
    let product_identifier = ns_string::get_static_str(env, product_identifier);
    let title = ns_string::get_static_str(env, title);
    let description = ns_string::get_static_str(env, description);
    let price: id = msg_class![env; NSNumber numberWithDouble:price];
    retain(env, price);
    {
        let host = env.objc.borrow_mut::<SKProductHostObject>(product);
        host.product_identifier = product_identifier;
        host.localized_title = title;
        host.localized_description = description;
        host.price = price;
    }
    autorelease(env, product)
}

const CATALOGUE: &[(&str, &str, &str)] = &[
    ("com.ea.mtx.827261", "武器输出模块", "永久性提高游戏过程中对敌方造成的伤害。"),
    ("com.ea.mtx.827281", "护甲完整性模块", "永久性减轻游戏过程中遭受的任何伤害。"),
    ("com.ea.mtx.827285", "信用点激增", "启用这项升级并在游戏过程中依靠打倒敌人获取更多分数。"),
];

fn make_fake_products(env: &mut Environment) -> id {
    let products: id = msg_class![env; NSMutableArray new];
    if fake_products_enabled() {
        for &(identifier, title, description) in CATALOGUE {
            let product = make_fake_product(env, identifier, title, description, 12.0);
            let _: () = msg![env; products addObject:product];
        }
    }
    products
}

fn deliver_products(env: &mut Environment, request: id, delegate: id, products: id, invalid: id) {
    let response: id = msg_class![env; SKProductsResponse new];
    {
        let host = env.objc.borrow_mut::<SKProductsResponseHostObject>(response);
        host.products = products;
        host.invalid_product_identifiers = invalid;
    }
    let sel = env.objc.register_host_selector(
        "productsRequest:didReceiveResponse:".to_string(), &mut env.mem);
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        let _: () = msg![env; delegate productsRequest:request didReceiveResponse:response];
    }
    autorelease(env, response);
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation SKProduct: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(SKProductHostObject {
        product_identifier: nil,
        localized_title: nil,
        localized_description: nil,
        price: nil,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)init {
    this
}

- (id)productIdentifier {
    env.objc
        .borrow::<SKProductHostObject>(this)
        .product_identifier
}

- (id)localizedTitle {
    env.objc
        .borrow::<SKProductHostObject>(this)
        .localized_title
}

- (id)localizedDescription {
    env.objc
        .borrow::<SKProductHostObject>(this)
        .localized_description
}

- (id)price {
    env.objc.borrow::<SKProductHostObject>(this).price
}

- (id)priceLocale {
    nil
}

- (bool)downloadable {
    false
}

- (id)downloadContentLengths {
    msg_class![env; NSArray array]
}

- (id)downloadContentVersion {
    ns_string::get_static_str(env, "")
}

- (())dealloc {
    let price = env.objc.borrow::<SKProductHostObject>(this).price;
    release(env, price);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

@implementation SKProductsResponse: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(SKProductsResponseHostObject {
        products: nil,
        invalid_product_identifiers: nil,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)init {
    this
}

- (id)products {
    env.objc.borrow::<SKProductsResponseHostObject>(this).products
}

- (id)invalidProductIdentifiers {
    env.objc.borrow::<SKProductsResponseHostObject>(this).invalid_product_identifiers
}

- (())dealloc {
    let products = env.objc.borrow::<SKProductsResponseHostObject>(this).products;
    let invalid = env.objc
        .borrow::<SKProductsResponseHostObject>(this)
        .invalid_product_identifiers;
    release(env, products);
    release(env, invalid);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

@implementation SKProductsRequest: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(SKProductsRequestHostObject {
        delegate: nil,
        product_identifiers: nil,
        preview: PreviewRequest::Idle,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithProductIdentifiers:(id)identifiers { // NSSet*
    retain(env, identifiers);
    let old = std::mem::replace(
        &mut env.objc.borrow_mut::<SKProductsRequestHostObject>(this).product_identifiers,
        identifiers,
    );
    release(env, old);
    this
}

- (())setDelegate:(id)delegate {
    let host = env.objc.borrow_mut::<SKProductsRequestHostObject>(this);
    host.delegate = delegate;
}

- (())start {
    if pc_offline_preview(env) {
        let started = env.objc.borrow_mut::<SKProductsRequestHostObject>(this).preview.start();
        if started {
            schedule_preview_callback(env, this, "touchhleDeliverOfflineCatalogue", nil);
        }
        return;
    }
    let delegate = env.objc.borrow::<SKProductsRequestHostObject>(this).delegate;
    if delegate == nil {
        return;
    }
    let products = make_fake_products(env);
    let invalid: id = msg_class![env; NSArray new];
    deliver_products(env, this, delegate, products, invalid);
}

- (())touchhleDeliverOfflineCatalogue {
    let (delegate, requested) = {
        let request = env.objc.borrow_mut::<SKProductsRequestHostObject>(this);
        if !request.preview.begin_delivery() { return; }
        if request.delegate == nil {
            request.preview.end_delivery();
            return;
        }
        (request.delegate, request.product_identifiers)
    };
    retain(env, delegate);
    let requested: id = msg![env; requested allObjects];
    let count: NSUInteger = msg![env; requested count];
    let products: id = msg_class![env; NSMutableArray new];
    let invalid: id = msg_class![env; NSMutableArray new];
    for index in 0..count {
        let identifier: id = msg![env; requested objectAtIndex:index];
        let value = ns_string::to_rust_string(env, identifier);
        if let Some(&(key, title, description)) = CATALOGUE.iter().find(|entry| entry.0 == value.as_ref()) {
            let product = make_fake_product(env, key, title, description, 12.0);
            let _: () = msg![env; products addObject:product];
        } else {
            let _: () = msg![env; invalid addObject:identifier];
        }
    }
    let matched: NSUInteger = msg![env; products count];
    log!("[DSOfflineStore] catalogue requested={count} available={matched}");
    deliver_products(env, this, delegate, products, invalid);
    let request = env.objc.borrow_mut::<SKProductsRequestHostObject>(this);
    if request.preview.end_delivery() && request.delegate == delegate {
        let selector = env.objc.register_host_selector("requestDidFinish:".to_owned(), &mut env.mem);
        let responds: bool = msg![env; delegate respondsToSelector:selector];
        if responds { let _: () = msg![env; delegate requestDidFinish:this]; }
    }
    release(env, delegate);
}

- (())cancel {
    let state = &mut env.objc.borrow_mut::<SKProductsRequestHostObject>(this).preview;
    if *state != PreviewRequest::Idle { *state = PreviewRequest::Cancelled; }
}

- (())dealloc {
    let identifiers = env.objc.borrow::<SKProductsRequestHostObject>(this).product_identifiers;
    release(env, identifiers);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

};

#[cfg(test)]
mod tests {
    use super::PreviewRequest;

    #[test]
    fn catalogue_has_one_pending_delivery_and_one_completion() {
        let mut state = PreviewRequest::default();
        assert!(state.start());
        assert!(!state.start());
        assert!(state.begin_delivery());
        assert!(!state.start());
        assert!(state.end_delivery());
        assert!(!state.end_delivery());
        assert!(state.start());
    }

    #[test]
    fn catalogue_can_be_cancelled_before_or_during_delivery() {
        let mut state = PreviewRequest::default();
        assert!(state.start());
        state = PreviewRequest::Cancelled;
        assert!(!state.begin_delivery());
        assert!(state.start());
        assert!(state.begin_delivery());
        state = PreviewRequest::Cancelled;
        assert!(!state.end_delivery());
    }
}
