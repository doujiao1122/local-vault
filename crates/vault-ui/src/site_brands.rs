// 由 branding/gen_site_icons.py 生成，数据源 Simple Icons (CC0) + 品牌色兜底。
// 格式：(品牌名, 桌面标识, 品牌色, 匹配关键词列表)
pub static SITE_BRANDS: &[(&str, &str, &str, &[&str])] = &[
    ("gmail", "M", "#EA4335", &["gmail.com", "mail.google.com"]),
    ("google", "G", "#4285F4", &["google.com", "google."]),
    ("github", "GH", "#181717", &["github.com", "github.io"]),
    ("qq", "QQ", "#1EBAFC", &["qq.com", "im.qq.com", "mail.qq.com"]),
    ("wechat", "微", "#07C160", &["weixin.qq.com", "wechat.com"]),
    ("taobao", "淘", "#E94F20", &["taobao.com", "tmall.com"]),
    ("alipay", "支", "#1677FF", &["alipay.com", "alipay.cn"]),
    ("baidu", "百", "#2932E1", &["baidu.com", "baidu.cn"]),
    ("bilibili", "B", "#00A1D6", &["bilibili.com", "bili2233.cn"]),
    ("zhihu", "知", "#0084FF", &["zhihu.com"]),
    ("tiktok", "抖", "#000000", &["tiktok.com", "douyin.com"]),
    ("xiaohongshu", "书", "#FF2442", &["xiaohongshu.com", "xhslink.com"]),
    ("apple", "", "#000000", &["apple.com", "icloud.com", "me.com"]),
    ("netflix", "N", "#E50914", &["netflix.com"]),
    ("spotify", "S", "#1ED760", &["spotify.com"]),
    ("steam", "S", "#000000", &["steampowered.com", "steamcommunity.com"]),
    ("discord", "D", "#5865F2", &["discord.com", "discord.gg"]),
    ("notion", "N", "#000000", &["notion.so", "notion.site"]),
    ("x", "X", "#000000", &["twitter.com", "x.com"]),
    ("facebook", "f", "#0866FF", &["facebook.com", "fb.com", "messenger.com"]),
    ("instagram", "IG", "#FF0069", &["instagram.com"]),
    ("dropbox", "D", "#0061FF", &["dropbox.com"]),
    ("figma", "F", "#F24E1E", &["figma.com"]),
    ("paypal", "P", "#002991", &["paypal.com", "paypal.cn"]),
    ("huawei", "华", "#FF0000", &["huawei.com", "huaweicloud.com", "vmall.com"]),
    ("cloudflare", "C", "#F38020", &["cloudflare.com"]),
    ("npm", "N", "#CB3837", &["npmjs.com"]),
    ("docker", "D", "#2496ED", &["docker.com", "docker.io", "hub.docker.com"]),
    ("gitlab", "G", "#FC6D26", &["gitlab.com"]),
    ("stackoverflow", "S", "#F58025", &["stackoverflow.com", "stackexchange.com"]),
    ("youtube", "Y", "#FF0000", &["youtube.com", "youtu.be"]),
    ("protonmail", "P", "#6D4AFF", &["protonmail.com", "proton.me"]),
    ("zoho", "Z", "#E42527", &["zoho.com"]),
    ("icloud", "☁", "#3693F3", &["icloud.com"]),
    ("139邮箱", "139", "#E60012", &["139.com", "139邮箱", "mail.139.com"]),
    ("163邮箱", "163", "#D32B2B", &["163.com", "126.com", "yeah.net", "163邮箱"]),
    ("outlook", "O", "#0F6CBD", &["outlook.com", "hotmail.com", "live.com", "outlook.office.com"]),
    ("microsoft", "M", "#0078D4", &["microsoft.com", "office.com", "onedrive.com", "skype.com"]),
    ("amazon", "a", "#FF9900", &["amazon.com", "amazon.cn", "amazon.co.jp"]),
    ("jd", "JD", "#E1251B", &["jd.com", "jingdong.com", "京东"]),
    ("weibo", "微", "#E6162D", &["weibo.com", "weibo.cn", "sina.com", "微博"]),
    ("tencent", "腾", "#0052D9", &["tencent.com", "腾讯云"]),
    ("aliyun", "阿", "#FF6A00", &["aliyun.com", "阿里云"]),
    ("12306", "铁", "#3B7CD9", &["12306.cn", "12306.com"]),
    ("icbc", "工", "#C8102E", &["icbc.com.cn", "工商银行"]),
    ("cmb", "招", "#C7000B", &["cmbchina.com", "招商银行"]),
    ("wikipedia", "W", "#3366CC", &["wikipedia.org", "wikipedia"]),
    ("telegram", "T", "#26A5E4", &["telegram.org", "t.me"]),
    ("whatsapp", "W", "#25D366", &["whatsapp.com", "wa.me"]),
    ("linkedin", "in", "#0A66C2", &["linkedin.com"]),
    ("reddit", "r", "#FF4500", &["reddit.com"]),
];

/// 根据网址或标题识别品牌，返回 (标识, 颜色)。未命中返回 None。
pub fn detect_site(url: &str, title: &str) -> Option<(&'static str, &'static str)> {
    let u = url.to_lowercase();
    let t = title.to_lowercase();
    let mut best: Option<(&str, &str, usize)> = None;
    for (_brand, mark, color, keys) in SITE_BRANDS {
        for k in *keys {
            if u.contains(*k) || t.contains(*k) {
                if best.map_or(true, |(_, _, len)| k.len() > len) {
                    best = Some((mark, color, k.len()));
                }
                break;
            }
        }
    }
    best.map(|(m, c, _)| (m, c))
}
