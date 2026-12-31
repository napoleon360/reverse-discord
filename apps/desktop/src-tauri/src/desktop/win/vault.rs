use crate::vault::{SecureVaultBackend, VaultIssue, SECRET_MAX};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredGetSessionTypes, CredReadW, CredWriteW, CREDENTIALW,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CRED_TYPE_MAXIMUM,
};

const COMMENT: &str =
    "Session de ce compte dans rcord. La supprimer déconnecte ce compte de rcord sur cet ordinateur.";

pub struct CredentialVault;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn absent(error: &windows::core::Error) -> bool {
    error.code() == ERROR_NOT_FOUND.to_hresult()
}

struct Found(*mut CREDENTIALW);

impl Found {
    fn read(name: &str) -> Result<Option<Found>, VaultIssue> {
        let name = wide(name);
        let mut found = std::ptr::null_mut();
        match unsafe { CredReadW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None, &mut found) } {
            Ok(()) if !found.is_null() => Ok(Some(Found(found))),
            Ok(()) => Ok(None),
            Err(error) if absent(&error) => Ok(None),
            Err(_) => Err(VaultIssue::Unavailable),
        }
    }

    fn credential(&self) -> &CREDENTIALW {
        unsafe { &*self.0 }
    }

    fn secret(&self) -> Vec<u8> {
        let credential = self.credential();
        if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
            return Vec::new();
        }
        unsafe {
            std::slice::from_raw_parts(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            )
        }
        .to_vec()
    }
}

impl Drop for Found {
    fn drop(&mut self) {
        unsafe { CredFree(self.0.cast()) };
    }
}

impl SecureVaultBackend for CredentialVault {
    fn ready(&self) -> bool {
        let mut longest = [0u32; CRED_TYPE_MAXIMUM.0 as usize];
        unsafe { CredGetSessionTypes(&mut longest) }.is_ok()
            && longest[CRED_TYPE_GENERIC.0 as usize] >= CRED_PERSIST_LOCAL_MACHINE.0
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, VaultIssue> {
        Ok(Found::read(name)?.map(|found| found.secret()))
    }

    fn write(&self, name: &str, account: &str, secret: &[u8]) -> Result<(), VaultIssue> {
        if secret.len() > SECRET_MAX {
            return Err(VaultIssue::Invalid);
        }
        let mut name = wide(name);
        let mut comment = wide(COMMENT);
        let mut user = wide(&format!("compte rcord {account}"));
        let mut secret = secret.to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            Comment: PWSTR(comment.as_mut_ptr()),
            CredentialBlobSize: secret.len() as u32,
            CredentialBlob: secret.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        unsafe { CredWriteW(&credential, 0) }.map_err(|_| VaultIssue::Refused)
    }

    fn erase(&self, name: &str) -> Result<(), VaultIssue> {
        let name = wide(name);
        match unsafe { CredDeleteW(PCWSTR(name.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) if absent(&error) => Ok(()),
            Err(_) => Err(VaultIssue::Refused),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{entry_name, Vault};

    const PREFIX: &str = "rcord-essai test ";
    const SERVER: &str = "https://essai.example.org";

    struct Cleared(String);

    impl Drop for Cleared {
        fn drop(&mut self) {
            let _ = CredentialVault.erase(&self.0);
        }
    }

    fn cleared(account: &str) -> Cleared {
        Cleared(entry_name(PREFIX, SERVER, account).expect("name"))
    }

    #[test]
    fn a_session_is_kept_replaced_and_removed_in_the_credential_manager() {
        let account = std::process::id().to_string();
        let entry = cleared(&account);
        assert!(CredentialVault.ready());
        let vault = Vault::new(Box::new(CredentialVault), PREFIX);
        assert_eq!(vault.read(SERVER, &account), Ok(None));
        let first = vault
            .adopt(SERVER, &account, &"a".repeat(64))
            .expect("adopted");
        assert_eq!(vault.read(SERVER, &account), Ok(Some(first.clone())));
        let second = vault
            .store(SERVER, &account, &"b".repeat(64), 5)
            .expect("stored");
        assert!(second.turn > first.turn);
        let found = Found::read(&entry.0).expect("read").expect("found");
        let credential = found.credential();
        assert_eq!(credential.Persist, CRED_PERSIST_LOCAL_MACHINE);
        assert_eq!(credential.Type, CRED_TYPE_GENERIC);
        let user = unsafe { credential.UserName.to_string() }.expect("user");
        assert_eq!(user, format!("compte rcord {account}"));
        drop(found);
        vault.erase(SERVER, &account).expect("erased");
        assert_eq!(vault.read(SERVER, &account), Ok(None));
        vault.erase(SERVER, &account).expect("nothing left");
    }

    #[test]
    fn windows_takes_the_largest_secret_and_the_largest_name() {
        let server = format!("https://{}.example.org", "a".repeat(235));
        let name = entry_name(PREFIX, &server, "18446744073709551615").expect("name");
        let entry = Cleared(name);
        let secret = vec![b'x'; SECRET_MAX];
        CredentialVault
            .write(&entry.0, "18446744073709551615", &secret)
            .expect("written");
        assert_eq!(CredentialVault.read(&entry.0), Ok(Some(secret)));
        assert_eq!(
            CredentialVault.write(&entry.0, "1", &vec![b'x'; SECRET_MAX + 1]),
            Err(VaultIssue::Invalid)
        );
    }
}
