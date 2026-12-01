//! Configuration helper for QR-linked native Android companion mode.
//!
//! Unlike `mobile-core` primary registration (which registers device 0 via SMS/OTP
//! and requires platform attestation), a native Android companion links via QR
//! code to an existing primary phone while presenting a consistent Android wire
//! identity:
//! - Raw TCP transport to `g.whatsapp.net:443` / `5222` (no WebSocket/Origin)
//! - 4-part Android `AppVersion` (skips WA Web version fetching)
//! - `ClientProfile` with `Platform::ANDROID`, `include_web_info = false`,
//!   real Android OS/build/model metadata, and a persistent `phone_id`
//! - `DevicePropsOverride` with `PlatformType::ANDROID_PHONE` and `"Android"`
//! - `MobileMediaHttpProfile::native_mms` so media uploads/downloads send an
//!   Android `User-Agent` and omit `Origin: https://web.whatsapp.com`

use wacore::client_profile::ClientProfile;
use wacore::download::{MobileMediaHttpProfile, MobileMediaHttpProfileError};
use wacore::store::DevicePropsOverride;
use waproto::whatsapp::device_props::{AppVersion, PlatformType};

/// Default WhatsApp native mobile TCP chat host.
pub const WHATSAPP_MOBILE_TCP_HOST: &str = "g.whatsapp.net";
/// Primary raw TCP port for native mobile Noise framing.
pub const WHATSAPP_MOBILE_TCP_PORT_PRIMARY: u16 = 443;
/// Fallback raw TCP port for native mobile Noise framing.
pub const WHATSAPP_MOBILE_TCP_PORT_FALLBACK: u16 = 5222;

/// Cohesive configuration for a QR-linked native Android companion session.
///
/// Building a companion through this config ensures the transport, 4-part
/// Android version, `ClientProfile`, `DeviceProps`, and media HTTP headers
/// stay aligned instead of creating a mismatched Web/Android hybrid.
#[derive(Debug, Clone)]
pub struct AndroidCompanionConfig {
    /// 4-part Android WhatsApp version `(primary, secondary, tertiary, quaternary)`,
    /// e.g. `(2, 26, 10, 75)`. Must be kept current as WhatsApp expires older builds.
    pub app_version: (u32, u32, u32, u32),
    /// Android OS version string, e.g. `"14"` or `"15"`.
    pub os_version: String,
    /// Android OS build ID, e.g. `"UP1A.231005.007"`.
    pub os_build_number: String,
    /// Device manufacturer, e.g. `"Google"` or `"Samsung"`.
    pub manufacturer: String,
    /// Device model/codename, e.g. `"Pixel 8"` or `"SM-S928B"`.
    pub device: String,
    /// Persistent installation UUID (must stay stable across reconnects for the
    /// same account store; do not rotate on every connect).
    pub phone_id: String,
    /// ISO-639-1 language code, e.g. `"en"`.
    pub locale_language: String,
    /// ISO-3166-1 alpha-2 country code, e.g. `"US"`.
    pub locale_country: String,
    /// Mobile country code (defaults to `"000"` when `None`).
    pub mcc: Option<String>,
    /// Mobile network code (defaults to `"000"` when `None`).
    pub mnc: Option<String>,
    /// Companion platform type in `DeviceProps` (defaults to `ANDROID_PHONE`).
    pub platform_type: PlatformType,
    /// TCP chat host (defaults to [`WHATSAPP_MOBILE_TCP_HOST`]).
    pub tcp_host: String,
    /// Primary TCP port (defaults to `443`).
    pub tcp_port_primary: u16,
    /// Fallback TCP port (defaults to `5222`).
    pub tcp_port_fallback: u16,
}

impl AndroidCompanionConfig {
    /// Creates a new Android companion configuration with explicit app version
    /// and stable `phone_id`.
    pub fn new(
        app_version: (u32, u32, u32, u32),
        os_version: impl Into<String>,
        os_build_number: impl Into<String>,
        manufacturer: impl Into<String>,
        device: impl Into<String>,
        phone_id: impl Into<String>,
    ) -> Self {
        Self {
            app_version,
            os_version: os_version.into(),
            os_build_number: os_build_number.into(),
            manufacturer: manufacturer.into(),
            device: device.into(),
            phone_id: phone_id.into(),
            locale_language: "en".to_string(),
            locale_country: "US".to_string(),
            mcc: None,
            mnc: None,
            platform_type: PlatformType::ANDROID_PHONE,
            tcp_host: WHATSAPP_MOBILE_TCP_HOST.to_string(),
            tcp_port_primary: WHATSAPP_MOBILE_TCP_PORT_PRIMARY,
            tcp_port_fallback: WHATSAPP_MOBILE_TCP_PORT_FALLBACK,
        }
    }

    pub fn with_locale(mut self, language: impl Into<String>, country: impl Into<String>) -> Self {
        self.locale_language = language.into();
        self.locale_country = country.into();
        self
    }

    pub fn with_mcc_mnc(mut self, mcc: impl Into<String>, mnc: impl Into<String>) -> Self {
        self.mcc = Some(mcc.into());
        self.mnc = Some(mnc.into());
        self
    }

    pub fn with_platform_type(mut self, platform_type: PlatformType) -> Self {
        self.platform_type = platform_type;
        self
    }

    pub fn with_tcp_endpoints(
        mut self,
        host: impl Into<String>,
        primary_port: u16,
        fallback_port: u16,
    ) -> Self {
        self.tcp_host = host.into();
        self.tcp_port_primary = primary_port;
        self.tcp_port_fallback = fallback_port;
        self
    }

    /// 3-part tuple passed to `ClientBuilder::with_version_override` so WA Web
    /// version fetching is bypassed.
    pub fn version_override_triple(&self) -> (u32, u32, u32) {
        (self.app_version.0, self.app_version.1, self.app_version.2)
    }

    /// Builds the matching `ClientProfile` for `ClientPayload.UserAgent`.
    pub fn client_profile(&self) -> ClientProfile {
        let mut profile = ClientProfile::android(&self.os_version)
            .with_manufacturer(&self.manufacturer)
            .with_device(&self.device)
            .with_os_build_number(&self.os_build_number)
            .with_app_version_quaternary(self.app_version.3)
            .with_phone_id(&self.phone_id)
            .with_locale(&self.locale_language, &self.locale_country);
        if let (Some(mcc), Some(mnc)) = (&self.mcc, &self.mnc) {
            profile = profile.with_mcc_mnc(mcc, mnc);
        }
        profile
    }

    /// Builds the matching `DevicePropsOverride` sent during QR companion registration.
    pub fn device_props_override(&self) -> DevicePropsOverride {
        let mut ver = AppVersion::default();
        ver.primary = Some(self.app_version.0);
        ver.secondary = Some(self.app_version.1);
        ver.tertiary = Some(self.app_version.2);
        ver.quaternary = Some(self.app_version.3);
        DevicePropsOverride::new()
            .with_os("Android")
            .with_version(ver)
            .with_platform_type(self.platform_type)
    }

    /// Builds the native Android media HTTP User-Agent string.
    pub fn media_user_agent(&self) -> String {
        let (p, s, t, q) = self.app_version;
        let mfr = self.manufacturer.replace(' ', "_");
        let dev = self.device.replace(' ', "_");
        format!(
            "WhatsApp/{p}.{s}.{t}.{q} Android/{} Device/{mfr}-{dev}",
            self.os_version
        )
    }

    /// Builds the matching [`MobileMediaHttpProfile`] (omits `Origin: https://web.whatsapp.com`).
    pub fn media_http_profile(&self) -> Result<MobileMediaHttpProfile, MobileMediaHttpProfileError> {
        MobileMediaHttpProfile::native_mms(self.media_user_agent())
    }

    /// Builds a raw TCP transport factory racing the primary (443) and fallback (5222)
    /// ports on [`Self::tcp_host`] without TLS or WebSocket upgrade.
    #[cfg(feature = "tokio-tcp-transport")]
    pub fn build_tcp_transport_factory(
        &self,
        runtime: std::sync::Arc<dyn wacore::runtime::Runtime>,
    ) -> Result<
        std::sync::Arc<dyn crate::transport::TransportFactory>,
        crate::transport::TokioTransportError,
    > {
        use std::sync::Arc;
        let primary = Arc::new(crate::transport::TokioTcpTransportFactory::new(
            &self.tcp_host,
            self.tcp_port_primary,
        )?);
        if self.tcp_port_fallback == 0 || self.tcp_port_fallback == self.tcp_port_primary {
            return Ok(primary);
        }
        let fallback = Arc::new(crate::transport::TokioTcpTransportFactory::new(
            &self.tcp_host,
            self.tcp_port_fallback,
        )?);
        Ok(Arc::new(crate::transport::RacingTransportFactory::new(
            primary, fallback, runtime,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wacore::store::Device;
    use waproto::whatsapp as wa;

    fn sample_config() -> AndroidCompanionConfig {
        AndroidCompanionConfig::new(
            (2, 26, 10, 75),
            "15",
            "AP3A.241005.015",
            "Google",
            "Pixel 8",
            "550e8400-e29b-41d4-a716-446655440000",
        )
        .with_locale("en", "US")
    }

    #[test]
    fn android_companion_registration_payload_is_consistent() {
        let cfg = sample_config();
        let mut device = Device::new();
        let (p, s, t) = cfg.version_override_triple();
        device.app_version_primary = p;
        device.app_version_secondary = s;
        device.app_version_tertiary = t;
        device.set_client_profile(cfg.client_profile());
        device.set_device_props(cfg.device_props_override());

        let payload = device.get_client_payload();
        assert!(payload.web_info.is_unset(), "native Android omits web_info");
        let ua = &payload.user_agent;
        assert_eq!(ua.platform, Some(wa::client_payload::user_agent::Platform::ANDROID));
        assert_eq!(ua.manufacturer.as_deref(), Some("Google"));
        assert_eq!(ua.device.as_deref(), Some("Pixel 8"));
        assert_eq!(ua.os_version.as_deref(), Some("15"));
        assert_eq!(ua.os_build_number.as_deref(), Some("AP3A.241005.015"));
        assert_eq!(
            ua.phone_id.as_deref(),
            Some("550e8400-e29b-41d4-a716-446655440000")
        );
        let ver = &ua.app_version;
        assert_eq!(ver.primary, Some(2));
        assert_eq!(ver.secondary, Some(26));
        assert_eq!(ver.tertiary, Some(10));
        assert_eq!(ver.quaternary, Some(75));

        let reg = &payload.device_pairing_data;
        let expected_hash = wacore::crypto::md5_digest(b"2.26.10.75");
        assert_eq!(reg.build_hash.as_deref(), Some(expected_hash.as_slice()));

        let decoded_props =
            <wa::DeviceProps as waproto::protobuf::Message>::decode_from_slice(
                reg.device_props.as_deref().unwrap(),
            )
            .unwrap();
        assert_eq!(decoded_props.os.as_deref(), Some("Android"));
        assert_eq!(decoded_props.platform_type, Some(PlatformType::ANDROID_PHONE));
        let dp_ver = &decoded_props.version;
        assert_eq!(dp_ver.quaternary, Some(75));
    }

    #[test]
    fn android_companion_login_payload_preserves_companion_device_id() {
        let cfg = sample_config();
        let mut device = Device::new();
        device.pn = Some("15551234567:12@s.whatsapp.net".parse().unwrap());
        let (p, s, t) = cfg.version_override_triple();
        device.app_version_primary = p;
        device.app_version_secondary = s;
        device.app_version_tertiary = t;
        device.set_client_profile(cfg.client_profile());

        let payload = device.get_client_payload();
        assert_eq!(payload.username, Some(15551234567));
        assert_eq!(payload.device, Some(12));
        assert!(payload.web_info.is_unset());
        let ver = &payload.user_agent.app_version;
        assert_eq!(ver.quaternary, Some(75));
    }

    #[test]
    fn android_companion_media_profile_omits_web_origin() {
        let cfg = sample_config();
        let profile = cfg.media_http_profile().expect("valid media profile");
        let mut req = wacore::net::HttpRequest::get("https://mmg.whatsapp.net/o1/v/t62.7118-24/x");
        req.headers.insert(
            "Origin".to_string(),
            wacore::net::WHATSAPP_WEB_ORIGIN.to_string(),
        );
        let applied = profile.apply(req);
        assert!(
            !applied
                .headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("origin")),
            "native Android media requests must strip WA Web Origin"
        );
        assert_eq!(
            applied.headers.get("User-Agent").map(String::as_str),
            Some("WhatsApp/2.26.10.75 Android/15 Device/Google-Pixel_8")
        );
    }
}
