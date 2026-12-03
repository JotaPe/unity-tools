use crate::{design::render_image, preview::Raster};
use gpui::RenderImage;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc},
    thread,
};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Key {
    extension: String,
    folder: bool,
    size: u32,
}

pub struct Icons {
    requests: mpsc::Sender<Key>,
    results: mpsc::Receiver<(Key, Option<Raster>)>,
    pending: HashSet<Key>,
    cache: HashMap<Key, Option<Arc<RenderImage>>>,
}
impl Icons {
    pub fn new(wake: async_channel::Sender<()>) -> Self {
        let (requests, receiver) = mpsc::channel::<Key>();
        let (sender, results) = mpsc::channel();
        thread::spawn(move || {
            #[cfg(windows)]
            let _com = platform::initialize();
            while let Ok(key) = receiver.recv() {
                let icon = platform::load(&key.extension, key.folder, key.size);
                if sender.send((key, icon)).is_err() {
                    break;
                }
                let _ = wake.try_send(());
            }
        });
        Self {
            requests,
            results,
            pending: HashSet::new(),
            cache: HashMap::new(),
        }
    }
    pub fn drain(&mut self) {
        while let Ok((key, image)) = self.results.try_recv() {
            self.pending.remove(&key);
            self.cache.insert(key, image.map(render_image));
        }
    }
    pub fn get(&mut self, extension: &str, folder: bool) -> Option<Arc<RenderImage>> {
        let key = Key {
            extension: extension.to_ascii_lowercase(),
            folder,
            size: 64,
        };
        if let Some(image) = self.cache.get(&key) {
            return image.clone();
        }
        if self.pending.insert(key.clone()) {
            let _ = self.requests.send(key);
        }
        None
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Raster;
    pub fn load(_: &str, folder: bool, size: u32) -> Option<Raster> {
        let size = size as usize;
        let mut rgba = vec![0; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let (x0, y0) = (x * 32 / size, y * 32 / size);
                let color = if folder
                    && (3..29).contains(&x0)
                    && ((10..26).contains(&y0) || (6..10).contains(&y0) && x0 < 14)
                {
                    [224, 180, 86, 255]
                } else if !folder
                    && (7..25).contains(&x0)
                    && (3..29).contains(&y0)
                    && x0 - y0.min(x0) < 16
                {
                    [177, 195, 211, 255]
                } else {
                    continue;
                };
                rgba[(y * size + x) * 4..(y * size + x) * 4 + 4].copy_from_slice(&color);
            }
        }
        Some(Raster {
            size: [size, size],
            rgba,
        })
    }
}

#[cfg(windows)]
mod platform {
    use super::Raster;
    use std::{
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{Shell::*, WindowsAndMessaging::*},
    };

    pub struct Com(bool, std::marker::PhantomData<std::rc::Rc<()>>);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: the guard is thread-bound and balances one successful initialization.
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }
    pub fn initialize() -> Com {
        // SAFETY: the reserved pointer is null and the apartment mode is valid.
        Com(
            unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0,
            std::marker::PhantomData,
        )
    }

    pub fn load(extension: &str, folder: bool, size: u32) -> Option<Raster> {
        // The dummy name requests only the registered type icon. No asset is opened.
        let name = if folder {
            "folder".to_owned()
        } else if extension.is_empty() {
            "file".to_owned()
        } else {
            format!("file.{extension}")
        };
        let wide = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        if !(1..=256).contains(&size) {
            return None;
        }
        // SAFETY: wide is NUL-terminated, info is writable with the declared size,
        // and a successful call transfers an icon that stays live through both renders.
        unsafe {
            let mut info: SHFILEINFOW = zeroed();
            let attributes = if folder {
                FILE_ATTRIBUTE_DIRECTORY
            } else {
                FILE_ATTRIBUTE_NORMAL
            };
            let result = SHGetFileInfoW(
                wide.as_ptr(),
                attributes,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_USEFILEATTRIBUTES | SHGFI_LARGEICON,
            );
            if result == 0 || info.hIcon.is_null() {
                return None;
            }
            let black = render(info.hIcon, size, 0);
            let white = render(info.hIcon, size, 255);
            DestroyIcon(info.hIcon);
            let (black, white) = (black?, white?);
            let mut rgba = Vec::with_capacity(black.len());
            for (dark, light) in black
                .as_chunks::<4>()
                .0
                .iter()
                .zip(white.as_chunks::<4>().0.iter())
            {
                // Rendering over two backgrounds also handles icons with legacy masks.
                let alpha = 255 - light[0].saturating_sub(dark[0]);
                let channel = |value: u8| {
                    if alpha == 0 {
                        0
                    } else {
                        (u32::from(value) * 255 / u32::from(alpha)).min(255) as u8
                    }
                };
                rgba.extend_from_slice(&[
                    channel(dark[2]),
                    channel(dark[1]),
                    channel(dark[0]),
                    alpha,
                ]);
            }
            Some(Raster {
                size: [size as usize, size as usize],
                rgba,
            })
        }
    }

    /// # Safety
    /// `icon` must remain valid for this call and `size` must be in 1..=256.
    unsafe fn render(icon: HICON, size: u32, background: u8) -> Option<Vec<u8>> {
        // SAFETY: the bounded dimensions describe a tightly packed 32-bit DIB;
        // the DC and bitmap are local, and CPU reads follow completed GDI draws.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = size as i32;
            info.bmiHeader.biHeight = -(size as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            if old.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(bitmap);
                return None;
            }
            let len = (size * size * 4) as usize;
            bits.cast::<u8>().write_bytes(background, len);
            let ok = DrawIconEx(
                dc,
                0,
                0,
                icon,
                size as i32,
                size as i32,
                0,
                null_mut(),
                DI_NORMAL,
            );
            let flushed = GdiFlush();
            let result = (ok != 0 && flushed != 0)
                .then(|| std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec());
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            result
        }
    }

    #[test]
    fn obtains_system_icons_without_files() {
        let _com = initialize();
        assert!(load("png", false, 0).is_none());
        assert!(load("png", false, u32::MAX).is_none());
        for (extension, folder) in [
            ("cs", false),
            ("png", false),
            ("unknown_unity_explorer", false),
            ("", true),
        ] {
            let icon = load(extension, folder, 32).expect("Windows did not return a file icon");
            assert_eq!(icon.rgba.len(), 32 * 32 * 4);
            assert!(
                icon.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] > 0)
            );
        }
    }
}
