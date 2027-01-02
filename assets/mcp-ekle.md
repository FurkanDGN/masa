MCP sunucuları `{dosya}` dosyasında durur. Kaydedince üç ajan da hemen kullanır, masa'yı yeniden başlatma.

Kullanıcı istediyse ekle. Gerektiğini sen düşünüyorsan önce sor. Adresi ya da paket adını uydurma, sunucunun kendi belgesinden al.

Dosya `{"ad": sunucu}` biçimindedir, dışında `mcpServers` yoktur. Sunucu iki türlü olur:

- Bu bilgisayarda çalışan: `{"command": "npx", "args": ["-y", "paket"], "env": {"AD": "değer"}}`
- Uzaktaki: `{"url": "https://…/mcp", "headers": {"ad": "değer"}}`

Kendi shell'in bu dosyaya yazamaz, masa'nın calistir aracını kullan. Ötekiler kaybolmasın diye dosyayı baştan yazma, yalnız kendi satırını ekle:

```
python3 - <<'SON'
import json, os
yol = "{dosya}"
hepsi = json.load(open(yol)) if os.path.exists(yol) else {}
hepsi["ad"] = {"command": "npx", "args": ["-y", "paket"]}
yeni = yol + ".yeni"
with open(os.open(yeni, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as f:
    json.dump(hepsi, f, ensure_ascii=False, indent=2)
os.replace(yeni, yol)
SON
```

Aynı ad varsa üstüne yazmadan önce kullanıcıya sor. Silmek için `hepsi.pop("ad")` yaz.

Sonra ac ile adını aç: araçları geliyorsa oldu, gelmiyorsa hatayı düzelt ya da eklediğini geri al. Uzaktaki sunucu giriş isterse kullanıcıya Ayarlar'dan giriş yapmasını söyle. Anahtar gerekiyorsa değerini sohbete yazma ve yazdırma; kullanıcıya dosyada nereye koyacağını söyle.
