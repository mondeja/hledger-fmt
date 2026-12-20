#[derive(Clone)]
pub(crate) enum FilePathOrStdin {
    FilePath(std::path::PathBuf),
    /// STDIN, with the path of its journal if `--stdin-filename` passes it
    Stdin(Option<std::path::PathBuf>),
}

impl FilePathOrStdin {
    pub fn to_string_lossy(&self) -> std::borrow::Cow<'_, str> {
        match self {
            FilePathOrStdin::FilePath(p) | FilePathOrStdin::Stdin(Some(p)) => p.to_string_lossy(),
            FilePathOrStdin::Stdin(None) => std::borrow::Cow::Borrowed("<stdin>"),
        }
    }
}

impl AsRef<std::path::Path> for FilePathOrStdin {
    fn as_ref(&self) -> &std::path::Path {
        match self {
            FilePathOrStdin::FilePath(path_buf) => path_buf.as_ref(),
            FilePathOrStdin::Stdin(_) => unreachable!(),
        }
    }
}

impl std::fmt::Display for FilePathOrStdin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FilePathOrStdin::FilePath(path_buf) | FilePathOrStdin::Stdin(Some(path_buf)) => {
                write!(f, "{}", path_buf.display())
            }
            FilePathOrStdin::Stdin(None) => write!(f, "[STDIN]"),
        }
    }
}

impl From<std::path::PathBuf> for FilePathOrStdin {
    fn from(p: std::path::PathBuf) -> Self {
        FilePathOrStdin::FilePath(p)
    }
}

#[cfg(any(test, feature = "tracing"))]
impl std::fmt::Debug for FilePathOrStdin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FilePathOrStdin::FilePath(path_buf) | FilePathOrStdin::Stdin(Some(path_buf)) => {
                write!(f, "{:?}", path_buf.display())
            }
            FilePathOrStdin::Stdin(None) => write!(f, "[STDIN]"),
        }
    }
}
