pub(super) const ASR_CONNECT_TIMEOUT_MESSAGE: &str = "连接豆包 ASR 超时，请检查网络或代理后重试。";
pub(crate) const ASR_NO_AUDIO_MESSAGE: &str = "本轮没有采集到音频，请检查麦克风输入设备并重试。";
const DOUBAO_NO_AUDIO_MESSAGE: &str =
    "豆包 ASR 未收到有效音频数据（错误码 45000002）。请检查麦克风输入设备并重试。";
pub(super) const ASR_FINAL_TIMEOUT_MESSAGE: &str = "等待豆包 ASR 最终结果超时，请检查网络后重试。";
pub(super) const ASR_CONNECTION_CLOSED_MESSAGE: &str =
    "豆包 ASR 连接已结束，但未返回完整最终结果。请重试，或检查网络稳定性。";

pub(super) fn classify_asr_error(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if error == ASR_NO_AUDIO_MESSAGE || error == DOUBAO_NO_AUDIO_MESSAGE {
        "ASR_NO_AUDIO"
    } else if error == ASR_CONNECT_TIMEOUT_MESSAGE
        || error == crate::aliyun_asr::ALIYUN_CONNECT_TIMEOUT_MESSAGE
    {
        "ASR_CONNECT_TIMEOUT"
    } else if error.contains("无法连接豆包 ASR")
        || error.contains("连接豆包 ASR 失败")
        || error.contains("无法连接阿里云 ASR")
        || error.contains("连接阿里云 ASR 失败")
    {
        "ASR_CONNECT_FAILED"
    } else if error.contains("认证")
        || error.contains("权限")
        || error.contains("App Key")
        || error.contains("Access Key")
        || error.contains("Resource ID")
        || error.contains("API Key")
        || error.contains("Workspace")
        || error.contains("Bearer")
        || error.contains("阿里云 ASR 认证")
    {
        "ASR_AUTH_MISSING"
    } else if error == ASR_FINAL_TIMEOUT_MESSAGE || error.contains("最终结果超时") {
        "ASR_FINAL_TIMEOUT"
    } else if (error.contains("发送") && error.contains("超时"))
        || error.contains("数据包超时")
        || error.contains("45000081")
    {
        "ASR_NETWORK_FAILED"
    } else if error == ASR_CONNECTION_CLOSED_MESSAGE
        || error.contains("连接已结束")
        || error.contains("连接已关闭")
        || error.contains("连接已中断")
        || lower.contains("connection closed")
        || lower.contains("connection reset")
        || lower.contains("already closed")
        || lower.contains("reset without closing handshake")
        || lower.contains("reset by peer")
        || lower.contains("broken pipe")
        || lower.contains("unexpected eof")
    {
        "ASR_CONNECTION_CLOSED"
    } else if lower.contains("dns")
        || lower.contains("resolve")
        || lower.contains("connect")
        || lower.contains("proxy")
        || lower.contains("tls")
    {
        "ASR_CONNECT_FAILED"
    } else if error.contains("超时") || lower.contains("timeout") || lower.contains("timed out") {
        "ASR_FINAL_TIMEOUT"
    } else {
        "ASR_NETWORK_FAILED"
    }
}

pub(super) fn is_success_code(code: i32) -> bool {
    code == 0 || code == 20_000_000
}

pub(super) fn friendly_asr_connection_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
    {
        "豆包 ASR 认证失败，请检查 API Key（或 App Key / Access Key）和 Resource ID。".to_string()
    } else if lower.contains("dns")
        || lower.contains("resolve")
        || lower.contains("timeout")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("connect")
        || lower.contains("proxy")
        || lower.contains("tls")
    {
        "无法连接豆包 ASR 服务，请检查网络、代理或防火墙设置。".to_string()
    } else {
        "连接豆包 ASR 失败，请检查网络、代理或服务状态后重试。".to_string()
    }
}

pub(super) fn friendly_asr_service_error(code: i32) -> String {
    match code {
        45_000_001 => {
            "豆包 ASR 请求参数无效（错误码 45000001）。请检查请求参数或语种配置后重试。".to_string()
        }
        45_000_002 => DOUBAO_NO_AUDIO_MESSAGE.to_string(),
        45_000_081 => {
            "豆包 ASR 等待音频数据包超时（错误码 45000081）。请检查网络连接后重试。".to_string()
        }
        45_000_151 => {
            "豆包 ASR 音频格式不受支持（错误码 45000151）。请检查麦克风采样率或声道设置后重试。"
                .to_string()
        }
        45_000_000..=45_999_999 => format!(
            "豆包 ASR 请求失败，错误码 {}。请稍后重试，或检查录音设备与请求配置。",
            code
        ),
        55_000_031 => "豆包 ASR 服务当前繁忙（错误码 55000031）。请稍后重试。".to_string(),
        400..=499 | 40_000_000..=44_999_999 | 46_000_000..=49_999_999 => format!(
            "豆包 ASR 认证或权限校验失败，错误码 {}。请检查 API Key（或 App Key / Access Key）、Resource ID 和服务权限。",
            code
        ),
        _ => format!(
            "豆包 ASR 服务返回错误码 {}。请稍后重试，或检查网络与豆包控制台配置。",
            code
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        classify_asr_error, friendly_asr_connection_error, friendly_asr_service_error,
        is_success_code, ASR_FINAL_TIMEOUT_MESSAGE,
    };
    use crate::asr_ws::final_text::missing_final_result_error;

    #[test]
    fn accepts_doubao_success_codes() {
        assert!(is_success_code(0));
        assert!(is_success_code(20_000_000));
        assert!(!is_success_code(400));
    }

    #[test]
    fn explains_common_asr_failures() {
        let auth_error = friendly_asr_connection_error("HTTP error: 401 Unauthorized");
        assert!(auth_error.contains("认证失败"));
        assert!(auth_error.contains("API Key"));
        assert!(auth_error.contains("App Key"));
        assert_eq!(classify_asr_error(&auth_error), "ASR_AUTH_MISSING");

        assert!(friendly_asr_connection_error("dns error").contains("无法连接"));

        let service_auth_error = friendly_asr_service_error(40_000_001);
        assert!(service_auth_error.contains("权限"));
        assert!(service_auth_error.contains("API Key"));
        assert_eq!(classify_asr_error(&service_auth_error), "ASR_AUTH_MISSING");
    }

    #[test]
    fn generic_handshake_failures_classify_as_connect_failed_instead_of_auth_missing() {
        let doubao_502 = friendly_asr_connection_error("HTTP error: 502 Bad Gateway");
        assert!(doubao_502.contains("连接豆包 ASR 失败"));
        assert_eq!(classify_asr_error(&doubao_502), "ASR_CONNECT_FAILED");

        let doubao_dns = friendly_asr_connection_error("dns lookup failed");
        assert_eq!(classify_asr_error(&doubao_dns), "ASR_CONNECT_FAILED");

        assert_eq!(
            classify_asr_error("连接阿里云 ASR 失败，请检查网络、代理或服务状态后重试。"),
            "ASR_CONNECT_FAILED"
        );
    }

    #[test]
    fn no_audio_is_distinct_from_network_failures_and_empty_transcripts() {
        assert_eq!(
            classify_asr_error(super::ASR_NO_AUDIO_MESSAGE),
            "ASR_NO_AUDIO"
        );
        let message = friendly_asr_service_error(45_000_002);
        assert!(message.contains("45000002"));
        assert_eq!(classify_asr_error(&message), "ASR_NO_AUDIO");
    }

    #[test]
    fn doubao_4500xxxx_business_codes_do_not_misclassify_as_auth_missing() {
        for (code, expected_hint) in [
            (45_000_001, "请求参数无效"),
            (45_000_081, "数据包超时"),
            (45_000_151, "音频格式不受支持"),
            (45_000_999, "请求失败"),
            (55_000_031, "当前繁忙"),
        ] {
            let msg = friendly_asr_service_error(code);
            assert!(msg.contains(expected_hint), "code={code}, msg={msg}");
            assert_eq!(
                classify_asr_error(&msg),
                "ASR_NETWORK_FAILED",
                "code={code}, msg={msg}"
            );
        }
    }

    #[test]
    fn aliyun_connect_timeout_and_ws_send_timeout_map_to_expected_error_codes() {
        assert_eq!(
            classify_asr_error(crate::aliyun_asr::ALIYUN_CONNECT_TIMEOUT_MESSAGE),
            "ASR_CONNECT_TIMEOUT"
        );
        assert_eq!(
            classify_asr_error("发送 ASR 音频包超时，请检查网络连接后重试。"),
            "ASR_NETWORK_FAILED"
        );
    }

    #[test]
    fn final_timeout_and_connection_closed_use_distinct_error_codes() {
        assert_eq!(
            classify_asr_error(ASR_FINAL_TIMEOUT_MESSAGE),
            "ASR_FINAL_TIMEOUT"
        );
        assert_eq!(
            missing_final_result_error(false),
            ASR_FINAL_TIMEOUT_MESSAGE.to_string()
        );
        assert_eq!(
            classify_asr_error(&missing_final_result_error(true)),
            "ASR_CONNECTION_CLOSED"
        );
        assert_eq!(
            classify_asr_error("豆包 ASR 连接已中断: connection closed"),
            "ASR_CONNECTION_CLOSED"
        );
    }
}
