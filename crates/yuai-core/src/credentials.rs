//! 凭据存储：Windows 使用系统凭据管理器（Credential Manager），其它平台只在测试中使用内存实现。
//! 设计上不提供明文文件降级路径。

use crate::error::AppError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const PROXY_CREDENTIAL_ID: &str = "YuAI:proxy";

pub fn provider_credential_id(provider_id: &str) -> String {
    format!("YuAI:provider:{provider_id}")
}

pub trait CredentialStore: Send + Sync {
    fn set(&self, id: &str, secret: &str) -> Result<(), AppError>;
    fn get(&self, id: &str) -> Result<Option<String>, AppError>;
    fn delete(&self, id: &str) -> Result<(), AppError>;
}

/// 测试与无系统凭据环境使用；仅存在于进程内存。
#[derive(Default)]
pub struct MemoryCredentialStore {
    items: Mutex<HashMap<String, String>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn set(&self, id: &str, secret: &str) -> Result<(), AppError> {
        let mut items = self
            .items
            .lock()
            .map_err(|_| AppError::credential("凭据存储被占用"))?;
        items.insert(id.to_string(), secret.to_string());
        Ok(())
    }

    fn get(&self, id: &str) -> Result<Option<String>, AppError> {
        let items = self
            .items
            .lock()
            .map_err(|_| AppError::credential("凭据存储被占用"))?;
        Ok(items.get(id).cloned())
    }

    fn delete(&self, id: &str) -> Result<(), AppError> {
        let mut items = self
            .items
            .lock()
            .map_err(|_| AppError::credential("凭据存储被占用"))?;
        items.remove(id);
        Ok(())
    }
}

#[cfg(windows)]
mod windows_store {
    use super::CredentialStore;
    use crate::error::AppError;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::{GetLastError, FILETIME};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Windows 凭据管理器实现。target 形如 `YuAI:provider:<uuid>`。
    pub struct WindowsCredentialStore;

    impl CredentialStore for WindowsCredentialStore {
        fn set(&self, id: &str, secret: &str) -> Result<(), AppError> {
            let target = wide(id);
            let mut blob = secret.as_bytes().to_vec();
            let cred = CREDENTIALW {
                Flags: 0,
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_ptr() as *mut u16,
                Comment: ptr::null_mut(),
                LastWritten: FILETIME {
                    dwLowDateTime: 0,
                    dwHighDateTime: 0,
                },
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                AttributeCount: 0,
                Attributes: ptr::null_mut(),
                TargetAlias: ptr::null_mut(),
                UserName: ptr::null_mut(),
            };
            let ok = unsafe { CredWriteW(&cred, 0) };
            if ok != 0 {
                Ok(())
            } else {
                let code = unsafe { GetLastError() };
                Err(AppError::credential(format!(
                    "无法把密钥写入 Windows 凭据管理器（错误码 {code}）"
                )))
            }
        }

        fn get(&self, id: &str) -> Result<Option<String>, AppError> {
            let target = wide(id);
            let mut pcred: *mut CREDENTIALW = ptr::null_mut();
            let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pcred) };
            if ok == 0 {
                let code = unsafe { GetLastError() };
                // ERROR_NOT_FOUND = 1168：未配置密钥属于正常状态
                if code == 1168 {
                    return Ok(None);
                }
                return Err(AppError::credential(format!(
                    "无法读取 Windows 凭据管理器（错误码 {code}）"
                )));
            }
            let result = unsafe {
                let cred = &*pcred;
                let len = cred.CredentialBlobSize as usize;
                if cred.CredentialBlob.is_null() || len == 0 {
                    String::new()
                } else {
                    let slice = std::slice::from_raw_parts(cred.CredentialBlob, len);
                    String::from_utf8_lossy(slice).into_owned()
                }
            };
            unsafe { CredFree(pcred as *const c_void) };
            if result.is_empty() {
                Ok(None)
            } else {
                Ok(Some(result))
            }
        }

        fn delete(&self, id: &str) -> Result<(), AppError> {
            let target = wide(id);
            let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok != 0 {
                return Ok(());
            }
            let code = unsafe { GetLastError() };
            if code == 1168 {
                Ok(())
            } else {
                Err(AppError::credential(format!(
                    "无法删除 Windows 凭据管理器中的密钥（错误码 {code}）"
                )))
            }
        }
    }
}

#[cfg(windows)]
pub use windows_store::WindowsCredentialStore;

/// 当前平台的系统凭据存储。非 Windows 平台没有系统凭据管理器实现，直接拒绝写入，避免明文落盘。
pub fn system_store() -> Arc<dyn CredentialStore> {
    #[cfg(windows)]
    {
        Arc::new(WindowsCredentialStore)
    }
    #[cfg(not(windows))]
    {
        Arc::new(UnsupportedCredentialStore)
    }
}

#[cfg(not(windows))]
pub struct UnsupportedCredentialStore;

#[cfg(not(windows))]
impl CredentialStore for UnsupportedCredentialStore {
    fn set(&self, _id: &str, _secret: &str) -> Result<(), AppError> {
        Err(AppError::credential(
            "当前系统没有可用的系统凭据存储，YuAI 仅支持在 Windows 上保存密钥。",
        ))
    }
    fn get(&self, _id: &str) -> Result<Option<String>, AppError> {
        Ok(None)
    }
    fn delete(&self, _id: &str) -> Result<(), AppError> {
        Ok(())
    }
}
