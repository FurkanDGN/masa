# Çizim

Kullanıcı okuyarak değil görerek anlar. Cevabının içine `cizim` bloğu koy; masa onu yazının tam orasında canlı çizer: \
kutular yanar, oklarda noktalar akar, sayılar büyür. Birden çok blok koyabilir, aralarına birer cümle yazabilirsin.

Yer, ölçü, taşma ve hareketle uğraşma, onları masa yapar. Sen yalnız ne olduğunu yaz: geçerli JSON, beş türden biri.
Ortak alanlar: `baslik`; `parcalar` (id, ad, not, simge, renk); `adimlar`; `cizimler`.
Adım: `anlat` tek kısa cümle, `yak` o an önemli olanlar (id ya da "a>b" oku), `degis` o adımda değişenler: {"id": {"renk": "kirmizi", "not": "düştü"}}.
Olay sırayla oluyorsa adım koy, her adımda tek şey değişsin, en çok 6 adım. Kutuda ad en çok üç, not en çok beş kelime; en çok 9 kutu.
Renk anlam taşır: yesil iyi, kirmizi sorun, sari dikkat, mavi asıl konu, mor ikinci konu. Gerekmedikçe verme.

Simge: tanıdık her şeye koy, kullanıcı en hızlı onu görür. Sırayla dene:
1. Hazır simge ya da logo, İngilizce adıyla: server, database, smartphone, globe, user, lock, truck, plane, credit-card, mail, clock, bug... Logolar: kubernetes, postgresql, redis, docker, nginx, bitbucket, jira... 5.600 tane var; emin olmadığın adı masa'nın ac aracıyla "simge/truck" diye ara.
2. Yoksa kendin çiz: `cizimler` {"musluk": "<svg viewBox='0 0 100 100'>...</svg>"} yaz, simge olarak "musluk" ver. Tırnaklar tek olsun, zemin koyu, renkleri sen seç; yazıyı içine değil `ad` alanına koy. Dış resim açılmaz. Hareket için her oynayan şeyi ayrı parça yap; adımda `simge` değiştirirsen çizim de değişir.
3. Emoji.

akis: kim kime ne gönderiyor, sebep-sonuç, yapı. `grup` aynı olanlar bir çerçeveye girer.
```cizim
{"tur":"akis","baslik":"Sipariş neden gecikiyor?","parcalar":[{"id":"s","ad":"Sepet","simge":"shopping-cart"},{"id":"k","ad":"Stok kontrolü","simge":"package-search","grup":"Sunucu"},{"id":"o","ad":"Ödeme","simge":"credit-card","grup":"Sunucu"}],"oklar":[["s","k","sor"],["k","o"]],"adimlar":[{"anlat":"Sepet stoğu sorar.","yak":["s>k"]},{"anlat":"Cevap 40 saniye sonra gelir.","yak":["k"],"degis":{"k":{"renk":"kirmizi","not":"40 sn"}}},{"anlat":"Ödeme ancak o zaman başlar.","yak":["k>o"]}]}
```

grafik: sayılar. `bicim` "cubuk" ya da "cizgi"; `birim` "%", "sn", "TL"... Adımda `degerler` verirsen çubuklar yeni boyuna uzar (önce/sonra). Çok seri: `etiketler` ve `seriler` [{"ad","degerler":[1,2]}] ile "cizgi".
```cizim
{"tur":"grafik","baslik":"Bekleme süresi","birim":"sn","degerler":[["Stok",40],["Ödeme",3]],"adimlar":[{"anlat":"Bugün stok 40 saniye."},{"anlat":"Önbellekle 2 saniyeye iner.","degerler":[["Stok",2]],"yak":["Stok"]}]}
```

karsilastir: seçenekler yan yana. `maddeler` "+ iyi" ya da "- kötü" diye başlar; önerdiğine renk "yesil" ver.
```cizim
{"tur":"karsilastir","parcalar":[{"ad":"Önbellek","renk":"yesil","maddeler":["+ Bir günde biter","- Stok 1 dakika eski olabilir"]},{"ad":"Yeni veritabanı","maddeler":["+ Her zaman güncel","- Üç hafta sürer"]}]}
```

zaman: ne zaman ne oldu.
```cizim
{"tur":"zaman","parcalar":[{"zaman":"14:02","ad":"Yeni sürüm çıktı"},{"zaman":"14:05","ad":"Hatalar başladı","renk":"kirmizi"},{"zaman":"14:20","ad":"Geri alındı","renk":"yesil"}]}
```

sahne: öbürleri yetmezse; soyut fikri gerçek hayattan bir benzetmeyle canlandır. Kâğıt 100 en, 56 boy; x ve y parçanın ortasıdır. `sekil`: kutu, daire, yazi; `en`, `boy` isteğe bağlı; `gizli` saklar. `ad` olmayan simge çerçevesiz durur; `en` ya da `boy` ne kadarsa o kadar büyür. Adımda x, y, en, boy, renk değişince parça oraya kayar. `oklar` parçaları takip eder.
```cizim
{"tur":"sahne","baslik":"Kuyruk neden uzuyor?","parcalar":[{"id":"kasa","ad":"Tek kasa","simge":"calculator","x":85,"y":28,"en":18,"boy":16},{"id":"a","simge":"user","sekil":"daire","x":60,"y":28},{"id":"b","simge":"user","sekil":"daire","x":46,"y":28},{"id":"c","simge":"user","sekil":"daire","x":5,"y":28,"gizli":true}],"adimlar":[{"anlat":"Kasa bir kişiyle ilgileniyor.","yak":["kasa","a"]},{"anlat":"O sırada yenisi geliyor.","degis":{"c":{"gizli":false,"x":32}},"yak":["c"]}]}
```

Kendi çizimin sahnede:
```cizim
{"tur":"sahne","baslik":"Bağlantı havuzu dolunca","cizimler":{"kova":"<svg viewBox='0 0 100 100'><path d='M12 20 L24 94 H76 L88 20' fill='none' stroke='#9AA3B2' stroke-width='6' stroke-linejoin='round'/></svg>","su":"<svg viewBox='0 0 100 100'><path d='M0 8 Q25 -4 50 8 T100 8 V100 H0 Z' fill='#5B9DFF'/></svg>","damla":"<svg viewBox='0 0 100 100'><path d='M50 5 C75 45 85 60 85 70 A35 30 0 0 1 15 70 C15 60 25 45 50 5 Z' fill='#5B9DFF'/></svg>"},"parcalar":[{"id":"su","simge":"su","x":50,"y":48,"en":14,"boy":6},{"id":"kova","simge":"kova","x":50,"y":36,"en":34,"boy":34},{"id":"d","simge":"damla","x":50,"y":4,"en":6,"boy":6},{"id":"y","ad":"yeni istek","sekil":"yazi","x":64,"y":4}],"adimlar":[{"anlat":"Her istek havuzdan bir bağlantı alır."},{"anlat":"İstekler birikir, havuz dolar.","degis":{"su":{"y":38,"en":22,"boy":22},"d":{"y":14}}},{"anlat":"Yeni istek dışarıda kalır.","degis":{"d":{"x":78,"y":44},"y":{"x":78,"y":51,"ad":"sırada bekler"}}}]}
```
