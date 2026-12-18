# -*- coding: utf-8 -*-
"""从 Simple Icons (CC0) 下载的 SVG 生成离线网站 logo 识别数据。
生成 site-icons.json（手机端 JS 与桌面端 Rust 共用数据源）。
"""
import re, json, os

BASE = os.path.dirname(os.path.abspath(__file__))
SVG_DIR = os.path.join(BASE, "_si_svg")

slugs = [
    'gmail', 'google', 'github', 'qq', 'wechat', 'taobao', 'alipay', 'baidu',
    'bilibili', 'zhihu', 'tiktok', 'xiaohongshu', 'apple', 'netflix', 'spotify',
    'steam', 'discord', 'notion', 'x', 'facebook', 'instagram', 'dropbox',
    'figma', 'paypal', 'huawei', 'cloudflare', 'npm', 'docker', 'gitlab',
    'stackoverflow', 'youtube', 'protonmail', 'zoho', 'icloud',
]

# 域名/标题匹配关键词（小写）
domains = {
    'gmail': ['gmail.com', 'mail.google.com'],
    'google': ['google.com', 'google.'],
    'github': ['github.com', 'github.io'],
    'qq': ['qq.com', 'im.qq.com', 'mail.qq.com'],
    'wechat': ['weixin.qq.com', 'wechat.com'],
    'taobao': ['taobao.com', 'tmall.com'],
    'alipay': ['alipay.com', 'alipay.cn'],
    'baidu': ['baidu.com', 'baidu.cn'],
    'bilibili': ['bilibili.com', 'bili2233.cn'],
    'zhihu': ['zhihu.com'],
    'tiktok': ['tiktok.com', 'douyin.com'],
    'xiaohongshu': ['xiaohongshu.com', 'xhslink.com'],
    'apple': ['apple.com', 'icloud.com', 'me.com'],
    'netflix': ['netflix.com'],
    'spotify': ['spotify.com'],
    'steam': ['steampowered.com', 'steamcommunity.com'],
    'discord': ['discord.com', 'discord.gg'],
    'notion': ['notion.so', 'notion.site'],
    'x': ['twitter.com', 'x.com'],
    'facebook': ['facebook.com', 'fb.com', 'messenger.com'],
    'instagram': ['instagram.com'],
    'dropbox': ['dropbox.com'],
    'figma': ['figma.com'],
    'paypal': ['paypal.com', 'paypal.cn'],
    'huawei': ['huawei.com', 'huaweicloud.com', 'vmall.com'],
    'cloudflare': ['cloudflare.com'],
    'npm': ['npmjs.com'],
    'docker': ['docker.com', 'docker.io', 'hub.docker.com'],
    'gitlab': ['gitlab.com'],
    'stackoverflow': ['stackoverflow.com', 'stackexchange.com'],
    'youtube': ['youtube.com', 'youtu.be'],
    'protonmail': ['protonmail.com', 'proton.me'],
    'zoho': ['zoho.com'],
    'icloud': ['icloud.com'],
}

# Simple Icons 无收录的品牌：用品牌色 + 文字标识兜底
textbrands = {
    '139邮箱': {'keys': ['139.com', '139邮箱', 'mail.139.com'], 'color': '#E60012', 'label': '139'},
    '163邮箱': {'keys': ['163.com', '126.com', 'yeah.net', '163邮箱'], 'color': '#D32B2B', 'label': '163'},
    'outlook': {'keys': ['outlook.com', 'hotmail.com', 'live.com', 'outlook.office.com'], 'color': '#0F6CBD', 'label': 'O'},
    'microsoft': {'keys': ['microsoft.com', 'office.com', 'onedrive.com', 'skype.com'], 'color': '#0078D4', 'label': 'M'},
    'amazon': {'keys': ['amazon.com', 'amazon.cn', 'amazon.co.jp'], 'color': '#FF9900', 'label': 'a'},
    'jd': {'keys': ['jd.com', 'jingdong.com', '京东'], 'color': '#E1251B', 'label': 'JD'},
    'weibo': {'keys': ['weibo.com', 'weibo.cn', 'sina.com', '微博'], 'color': '#E6162D', 'label': '微'},
    'tencent': {'keys': ['tencent.com', '腾讯云'], 'color': '#0052D9', 'label': '腾'},
    'aliyun': {'keys': ['aliyun.com', '阿里云'], 'color': '#FF6A00', 'label': '阿'},
    '12306': {'keys': ['12306.cn', '12306.com'], 'color': '#3B7CD9', 'label': '铁'},
    'icbc': {'keys': ['icbc.com.cn', '工商银行'], 'color': '#C8102E', 'label': '工'},
    'cmb': {'keys': ['cmbchina.com', '招商银行'], 'color': '#C7000B', 'label': '招'},
    'wikipedia': {'keys': ['wikipedia.org', 'wikipedia'], 'color': '#3366CC', 'label': 'W'},
    'telegram': {'keys': ['telegram.org', 't.me'], 'color': '#26A5E4', 'label': 'T'},
    'whatsapp': {'keys': ['whatsapp.com', 'wa.me'], 'color': '#25D366', 'label': 'W'},
    'linkedin': {'keys': ['linkedin.com'], 'color': '#0A66C2', 'label': 'in'},
    'reddit': {'keys': ['reddit.com'], 'color': '#FF4500', 'label': 'r'},
}

# 桌面端 Slint 用简短标识（品牌色 + mark）
marks = {
    'gmail': 'M', 'google': 'G', 'github': 'GH', 'qq': 'QQ', 'wechat': '微',
    'taobao': '淘', 'alipay': '支', 'baidu': '百', 'bilibili': 'B', 'zhihu': '知',
    'tiktok': '抖', 'xiaohongshu': '书', 'apple': '', 'netflix': 'N', 'spotify': 'S',
    'steam': 'S', 'discord': 'D', 'notion': 'N', 'x': 'X', 'facebook': 'f',
    'instagram': 'IG', 'dropbox': 'D', 'figma': 'F', 'paypal': 'P', 'huawei': '华',
    'cloudflare': 'C', 'npm': 'N', 'docker': 'D', 'gitlab': 'G', 'stackoverflow': 'S',
    'youtube': 'Y', 'protonmail': 'P', 'zoho': 'Z', 'icloud': '☁',
    '139邮箱': '139', '163邮箱': '163', 'outlook': 'O', 'microsoft': 'M',
    'amazon': 'a', 'jd': 'JD', 'weibo': '微', 'tencent': '腾', 'aliyun': '阿',
    '12306': '铁', 'icbc': '工', 'cmb': '招', 'wikipedia': 'W', 'telegram': 'T',
    'whatsapp': 'W', 'linkedin': 'in', 'reddit': 'r',
}

data = {}
for slug in slugs:
    p = os.path.join(SVG_DIR, slug + '.svg')
    if not os.path.exists(p):
        continue
    s = open(p, encoding='utf-8').read()
    m = re.search(r'fill="(#[0-9A-Fa-f]{6})"', s)
    color = m.group(1) if m else '#5B7CFA'
    paths = re.findall(r'<path[^>]*\bd="([^"]+)"', s)
    if paths:
        data[slug] = {'color': color, 'paths': paths, 'keys': domains.get(slug, []), 'mark': marks.get(slug, '')}

for name, info in textbrands.items():
    data[name] = {'color': info['color'], 'label': info['label'], 'keys': info['keys'], 'mark': marks.get(name, info['label'])}

out = os.path.join(BASE, 'site-icons.json')
with open(out, 'w', encoding='utf-8') as f:
    json.dump(data, f, ensure_ascii=False, separators=(',', ':'))

print('品牌数:', len(data))
print('SVG 品牌:', sum(1 for v in data.values() if 'paths' in v))
print('文字品牌:', sum(1 for v in data.values() if 'label' in v))
print('输出:', out, os.path.getsize(out), 'bytes')
