use crate::passkey_bridge::{
    assertion_json, assertion_request, creation, registration_json, CeremonyRequest, Creation,
    Request, UNSUPPORTED,
};
use serde_json::Value;
use tauri::WebviewWindow;
use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Networking::WindowsWebServices::{
    WebAuthNAuthenticatorGetAssertion, WebAuthNAuthenticatorMakeCredential, WebAuthNFreeAssertion,
    WebAuthNFreeCredentialAttestation, WebAuthNGetApiVersionNumber, WebAuthNGetErrorName,
    WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE, WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY,
    WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS, WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
    WEBAUTHN_CLIENT_DATA, WEBAUTHN_CLIENT_DATA_CURRENT_VERSION, WEBAUTHN_COSE_CREDENTIAL_PARAMETER,
    WEBAUTHN_COSE_CREDENTIAL_PARAMETERS, WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
    WEBAUTHN_CREDENTIAL, WEBAUTHN_CREDENTIALS, WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
    WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY, WEBAUTHN_HASH_ALGORITHM_SHA_256,
    WEBAUTHN_RP_ENTITY_INFORMATION, WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
    WEBAUTHN_USER_ENTITY_INFORMATION, WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
    WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
};

const OPTIONS_VERSION: u32 = 1;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn bytes(pointer: *const u8, length: u32) -> Vec<u8> {
    if pointer.is_null() || length == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(pointer, length as usize) }.to_vec()
}

fn failure(code: HRESULT) -> String {
    let name = unsafe { WebAuthNGetErrorName(code) };
    if name.is_null() {
        return "NotAllowedError".into();
    }
    let text = unsafe { name.to_string() }.unwrap_or_default();
    if text.contains("NotSupported") {
        UNSUPPORTED.into()
    } else if text.is_empty() {
        "NotAllowedError".into()
    } else {
        text
    }
}

fn available() -> bool {
    let version = unsafe { WebAuthNGetApiVersionNumber() };
    version >= 1
}

fn credential_list(ids: &mut [Vec<u8>]) -> Vec<WEBAUTHN_CREDENTIAL> {
    ids.iter_mut()
        .map(|id| WEBAUTHN_CREDENTIAL {
            dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
            cbId: id.len() as u32,
            pbId: id.as_mut_ptr(),
            pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
        })
        .collect()
}

fn make_credential(window: isize, mut ceremony: Creation) -> Result<Value, String> {
    if !available() {
        return Err(UNSUPPORTED.into());
    }
    let rp_id = wide(&ceremony.rp_id);
    let rp_name = wide(&ceremony.rp_name);
    let user_name = wide(&ceremony.user_name);
    let display_name = wide(&ceremony.display_name);
    let mut client_data = ceremony.client_data.clone().into_bytes();
    let rp = WEBAUTHN_RP_ENTITY_INFORMATION {
        dwVersion: WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
        pwszId: PCWSTR(rp_id.as_ptr()),
        pwszName: PCWSTR(rp_name.as_ptr()),
        pwszIcon: PCWSTR::null(),
    };
    let user = WEBAUTHN_USER_ENTITY_INFORMATION {
        dwVersion: WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
        cbId: ceremony.user_id.len() as u32,
        pbId: ceremony.user_id.as_mut_ptr(),
        pwszName: PCWSTR(user_name.as_ptr()),
        pwszIcon: PCWSTR::null(),
        pwszDisplayName: PCWSTR(display_name.as_ptr()),
    };
    let mut parameters = ceremony
        .algorithms
        .iter()
        .map(|algorithm| WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
            dwVersion: WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
            pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
            lAlg: *algorithm,
        })
        .collect::<Vec<_>>();
    let algorithms = WEBAUTHN_COSE_CREDENTIAL_PARAMETERS {
        cCredentialParameters: parameters.len() as u32,
        pCredentialParameters: parameters.as_mut_ptr(),
    };
    let client = WEBAUTHN_CLIENT_DATA {
        dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
        cbClientDataJSON: client_data.len() as u32,
        pbClientDataJSON: client_data.as_mut_ptr(),
        pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
    };
    let mut excluded = credential_list(&mut ceremony.exclude);
    let options = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS {
        dwVersion: OPTIONS_VERSION,
        dwTimeoutMilliseconds: ceremony.timeout_ms,
        CredentialList: WEBAUTHN_CREDENTIALS {
            cCredentials: excluded.len() as u32,
            pCredentials: excluded.as_mut_ptr(),
        },
        dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY,
        bRequireResidentKey: true.into(),
        dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
        dwAttestationConveyancePreference: WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE,
        ..Default::default()
    };
    let attestation = unsafe {
        WebAuthNAuthenticatorMakeCredential(
            HWND(window as _),
            &rp,
            &user,
            &algorithms,
            &client,
            Some(&options),
        )
    }
    .map_err(|error| failure(error.code()))?;
    if attestation.is_null() {
        return Err("NotAllowedError".into());
    }
    let answer = unsafe {
        let made = &*attestation;
        registration_json(
            &bytes(made.pbCredentialId, made.cbCredentialId),
            &ceremony.client_data,
            &bytes(made.pbAttestationObject, made.cbAttestationObject),
            made.dwUsedTransport,
        )
    };
    unsafe { WebAuthNFreeCredentialAttestation(Some(attestation)) };
    Ok(answer)
}

fn get_assertion(window: isize, mut ceremony: Request) -> Result<Value, String> {
    if !available() {
        return Err(UNSUPPORTED.into());
    }
    let rp_id = wide(&ceremony.rp_id);
    let mut client_data = ceremony.client_data.clone().into_bytes();
    let client = WEBAUTHN_CLIENT_DATA {
        dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
        cbClientDataJSON: client_data.len() as u32,
        pbClientDataJSON: client_data.as_mut_ptr(),
        pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
    };
    let mut allowed = credential_list(&mut ceremony.allow);
    let options = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
        dwVersion: OPTIONS_VERSION,
        dwTimeoutMilliseconds: ceremony.timeout_ms,
        CredentialList: WEBAUTHN_CREDENTIALS {
            cCredentials: allowed.len() as u32,
            pCredentials: allowed.as_mut_ptr(),
        },
        dwAuthenticatorAttachment: WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY,
        dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
        ..Default::default()
    };
    let assertion = unsafe {
        WebAuthNAuthenticatorGetAssertion(
            HWND(window as _),
            PCWSTR(rp_id.as_ptr()),
            &client,
            Some(&options),
        )
    }
    .map_err(|error| failure(error.code()))?;
    if assertion.is_null() {
        return Err("NotAllowedError".into());
    }
    let answer = unsafe {
        let made = &*assertion;
        assertion_json(
            &bytes(made.Credential.pbId, made.Credential.cbId),
            &ceremony.client_data,
            &bytes(made.pbAuthenticatorData, made.cbAuthenticatorData),
            &bytes(made.pbSignature, made.cbSignature),
            &bytes(made.pbUserId, made.cbUserId),
        )
    };
    unsafe { WebAuthNFreeAssertion(assertion) };
    Ok(answer)
}

fn handle(window: &WebviewWindow) -> Result<isize, String> {
    window
        .hwnd()
        .map(|hwnd| hwnd.0 as isize)
        .map_err(|_| UNSUPPORTED.to_string())
}

#[tauri::command]
pub async fn webauthn_register(
    window: WebviewWindow,
    request: CeremonyRequest,
) -> Result<Value, String> {
    let ceremony = creation(&request).map_err(String::from)?;
    let parent = handle(&window)?;
    tauri::async_runtime::spawn_blocking(move || make_credential(parent, ceremony))
        .await
        .map_err(|_| "NotAllowedError".to_string())?
}

#[tauri::command]
pub async fn webauthn_authenticate(
    window: WebviewWindow,
    request: CeremonyRequest,
) -> Result<Value, String> {
    let ceremony = assertion_request(&request).map_err(String::from)?;
    let parent = handle(&window)?;
    tauri::async_runtime::spawn_blocking(move || get_assertion(parent, ceremony))
        .await
        .map_err(|_| "NotAllowedError".to_string())?
}
