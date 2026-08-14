"""
从 app-icon.png 生成所有 Tauri 平台图标。

关键：用 BMP DIB 格式（BITMAPINFOHEADER）构造 ICO 文件，
而非 PNG-in-ICO。Windows XP+ 完全支持 BMP-in-ICO，
且所有 Windows UI 上下文都能正确读取。
"""

from PIL import Image
import os
import struct
from io import BytesIO

SOURCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'app-icon.png')
ICONS_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                         'crates', 'cvault-gui', 'src-tauri', 'icons')
# 确保图标目录存在
os.makedirs(ICONS_DIR, exist_ok=True)

print(f"Source: {SOURCE}")
print(f"Target: {ICONS_DIR}")

src = Image.open(SOURCE).convert('RGBA')
print(f"Source size: {src.size}")

# 1. icon.png：512x512
src.resize((512, 512), Image.LANCZOS).save(os.path.join(ICONS_DIR, 'icon.png'), 'PNG')
print("✓ icon.png")

# 2. icon.ico：BMP DIB 格式（保证 Windows 全平台兼容）
def make_bmp_dib(img_rgba):
    """
    把 RGBA Image 转 BITMAPINFOHEADER DIB（不带文件头的 BMP）。
    Windows ICO 用的就是这种格式。
    """
    w, h = img_rgba.size
    pixels = img_rgba.load()

    # BMP 行从底到顶，每行 4 字节对齐
    row_bytes = w * 4
    padded_row_bytes = (row_bytes + 3) & ~3

    # AND mask：32-bit 图标可用 1-bit alpha mask
    # 但我们用 32-bit BI_BITFIELDS，省掉 AND mask
    # mask_size = padded_row_bytes * h (不用 AND mask 因为是 32-bit)
    pixel_data_size = padded_row_bytes * h

    # BITMAPINFOHEADER (40 bytes)
    bih = struct.pack('<IiiHHIIiiII',
        40,                # biSize
        w,                 # biWidth
        h * 2,             # biHeight (XOR + AND mask)
        1,                 # biPlanes
        32,                # biBitCount
        0,                 # biCompression (BI_RGB)
        pixel_data_size,   # biSizeImage
        0,                 # biXPelsPerMeter
        0,                 # biYPelsPerMeter
        0,                 # biClrUsed
        0                  # biClrImportant
    )

    # Pixel data: BGRA, 从底到顶
    pixel_bytes = bytearray(pixel_data_size)
    for y in range(h):
        src_y = h - 1 - y  # 翻转
        for x in range(w):
            r, g, b, a = pixels[x, src_y]
            # BGRA 格式
            off = y * padded_row_bytes + x * 4
            pixel_bytes[off + 0] = b
            pixel_bytes[off + 1] = g
            pixel_bytes[off + 2] = r
            pixel_bytes[off + 3] = a

    return bih + bytes(pixel_bytes)


ico_sizes = [16, 24, 32, 48, 64, 128, 256]
ico_chunks = []
for size in ico_sizes:
    img = src.resize((size, size), Image.LANCZOS)
    bmp_data = make_bmp_dib(img)
    ico_chunks.append(bmp_data)

# ICO header: 6 bytes
#   reserved (2) = 0
#   type (2) = 1 (ICO)
#   count (2) = N
ico_header = struct.pack('<HHH', 0, 1, len(ico_sizes))

# ICONDIRENTRY: 16 bytes per icon
#   width (1), height (1), colorCount (1), reserved (1)
#   planes (2) = 1
#   bitCount (2) = 32
#   bytesInRes (4)
#   imageOffset (4)
icon_entries = b''
icon_data = b''
offset = 6 + 16 * len(ico_sizes)

for i, bmp in enumerate(ico_chunks):
    size = ico_sizes[i]
    w_byte = size if size < 256 else 0  # 0 表示 256
    h_byte = size if size < 256 else 0
    entry = struct.pack('<BBBBHHII',
        w_byte, h_byte, 0, 0, 1, 32, len(bmp), offset)
    icon_entries += entry
    icon_data += bmp
    offset += len(bmp)

ico_full = ico_header + icon_entries + icon_data
with open(os.path.join(ICONS_DIR, 'icon.ico'), 'wb') as f:
    f.write(ico_full)
print(f"✓ icon.ico (BMP DIB, {ico_sizes}, {len(ico_full)} bytes)")

# 3. 32x32.png, 128x128.png, 128x128@2x.png
src.resize((32, 32), Image.LANCZOS).save(os.path.join(ICONS_DIR, '32x32.png'), 'PNG')
print("✓ 32x32.png")
src.resize((128, 128), Image.LANCZOS).save(os.path.join(ICONS_DIR, '128x128.png'), 'PNG')
print("✓ 128x128.png")
src.resize((256, 256), Image.LANCZOS).save(os.path.join(ICONS_DIR, '128x128@2x.png'), 'PNG')
print("✓ 128x128@2x.png")

# 4. iOS 图标
ios_sizes = [
    (20, 1), (20, 2), (20, 3),
    (29, 1), (29, 2), (29, 3),
    (40, 1), (40, 2), (40, 3),
    (60, 2), (60, 3),
    (76, 1), (76, 2),
    (83.5, 2),
    (512, 2),
]
ios_dir = os.path.join(ICONS_DIR, 'ios')
os.makedirs(ios_dir, exist_ok=True)
for size, scale in ios_sizes:
    actual = int(size * scale)
    name = f'AppIcon-{size}x{size}'
    if scale != 1:
        name += f'@{scale}x'
    if size == 83.5:
        name = 'AppIcon-83.5x83.5@2x'
    src.resize((actual, actual), Image.LANCZOS).save(os.path.join(ios_dir, name + '.png'), 'PNG')
print(f"✓ iOS ({len(ios_sizes)} icons)")

# 5. Android
android_sizes = {
    'mdpi': 48,
    'hdpi': 72,
    'xhdpi': 96,
    'xxhdpi': 144,
    'xxxhdpi': 192,
}
android_dir = os.path.join(ICONS_DIR, 'android')
for density, size in android_sizes.items():
    subdir = os.path.join(android_dir, f'mipmap-{density}')
    os.makedirs(subdir, exist_ok=True)
    src.resize((size, size), Image.LANCZOS).save(os.path.join(subdir, 'ic_launcher.png'), 'PNG')
    src.resize((size, size), Image.LANCZOS).save(os.path.join(subdir, 'ic_launcher_foreground.png'), 'PNG')
    src.resize((size, size), Image.LANCZOS).save(os.path.join(subdir, 'ic_launcher_round.png'), 'PNG')
print(f"✓ Android ({len(android_sizes)} densities)")

# 6. Windows Store Logo
winstore_sizes = {
    'Square30x30Logo': 30,
    'Square44x44Logo': 44,
    'Square71x71Logo': 71,
    'Square89x89Logo': 89,
    'Square107x107Logo': 107,
    'Square142x142Logo': 142,
    'Square150x150Logo': 150,
    'Square284x284Logo': 284,
    'Square310x310Logo': 310,
    'StoreLogo': 50,
}
for name, size in winstore_sizes.items():
    src.resize((size, size), Image.LANCZOS).save(os.path.join(ICONS_DIR, name + '.png'), 'PNG')
print(f"✓ Windows Store ({len(winstore_sizes)} logos)")

# 7. icon.icns - macOS
icns_path = os.path.join(ICONS_DIR, 'icon.icns')
try:
    chunks = []
    for size, code in [(512, b'ic09'), (256, b'ic08'), (128, b'ic07'), (32, b'ic04')]:
        img = src.resize((size, size), Image.LANCZOS)
        buf = BytesIO()
        img.save(buf, 'PNG')
        data = buf.getvalue()
        chunk = code + struct.pack('>I', len(data) + 8) + data
        chunks.append(chunk)
    body = b''.join(chunks)
    header = b'icns' + struct.pack('>I', len(body) + 8)
    with open(icns_path, 'wb') as f:
        f.write(header + body)
    print(f"✓ icon.icns ({len(chunks)} resolutions)")
except Exception as e:
    print(f"! icon.icns 失败: {e}")

print("\n所有图标生成完毕。")