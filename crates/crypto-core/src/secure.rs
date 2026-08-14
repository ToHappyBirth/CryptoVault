pub struct SecuredString {
    inner: Vec<u8>,
}

impl SecuredString {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { inner: bytes }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.inner
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        std::mem::take(&mut self.inner)
    }
}

impl Drop for SecuredString {
    fn drop(&mut self) {
        self.inner.fill(0);
    }
}

impl From<String> for SecuredString {
    fn from(s: String) -> Self {
        Self {
            inner: s.into_bytes(),
        }
    }
}

impl From<&str> for SecuredString {
    fn from(s: &str) -> Self {
        Self {
            inner: s.as_bytes().to_vec(),
        }
    }
}
