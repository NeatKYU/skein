//! 맥 커서 크기: 시스템 설정 → 손쉬운 사용 → 디스플레이 → 포인터 크기.
use objc2::AnyThread;
use objc2_foundation::{NSString, NSUserDefaults};

/// 커서를 키운 배수 (1~4). 바꾼 적이 없거나 못 읽으면 1
pub fn scale() -> f64 {
    objc2::rc::autoreleasepool(|_| {
        NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&NSString::from_str("com.apple.universalaccess")))
            .map_or(1.0, |d| d.doubleForKey(&NSString::from_str("mouseDriverCursorSize")))
            .clamp(1.0, 4.0)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn scale_is_in_range() {
        let s = super::scale();
        println!("커서 {s}배");
        assert!((1.0..=4.0).contains(&s));
    }
}
