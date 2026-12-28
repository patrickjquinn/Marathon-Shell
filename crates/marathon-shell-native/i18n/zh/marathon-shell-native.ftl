## 电池警告

battery-low-title = 电量低
battery-low-body = 剩余 { $level }%
battery-lower-title = 电量低
battery-lower-body = 剩余 { $level }%，请尽快连接充电器。
battery-very-low-title = 电量极低
battery-very-low-body = 剩余 { $level }%，请立即连接充电器。
battery-saver-auto-title = 省电模式已开启
battery-saver-auto-body = 电量 { $level }%。充电后省电模式自动关闭。
battery-critical-title = 电量危急
# $action 是设备接下来的动作：PowerOff、Hibernate 或 HybridSleep。
battery-critical-body = { $action ->
    [Hibernate] 设备将在 10 秒后休眠，以防数据丢失
    [HybridSleep] 设备将在 10 秒后休眠，以防数据丢失
   *[other] 设备将在 10 秒后关机，以防数据丢失
}

## 蓝牙、定位与调制解调器

bluetooth-unknown-device = 未知设备
bluetooth-app = 蓝牙
bluetooth-open = 打开
bluetooth-cancel = 取消
bluetooth-files = { $count } 个文件
bluetooth-sending = 正在发送到 { $device }
bluetooth-sent = 已发送到 { $device }
bluetooth-send-failed = 无法发送到 { $device }
bluetooth-unreachable = 设备未应答
bluetooth-declined = 设备未接受
bluetooth-accept = 接受来自 { $device } 的文件？
bluetooth-not-paired = 未配对
bluetooth-accept-action = 接受
bluetooth-decline = 拒绝
bluetooth-receiving = 正在从 { $device } 接收
bluetooth-received = 已接收 { $name }
# $folder 是保存位置，如“图片”或“下载”。
bluetooth-received-body = 来自 { $device } · 保存在 { $folder }
bluetooth-receive-failed = 未接收到 { $name }
location-client-failed = 无法创建定位客户端
location-start-failed = 无法启动定位更新
modem-none = 没有可用的调制解调器

## Wi-Fi 与热点

network-rejected = NetworkManager 拒绝了连接（配置有误）
network-wrong-password = 密码错误
network-timeout = 连接超时
network-not-found = 未找到网络
# $message 是 NetworkManager 自己给出的原因，为英文。
network-failed-because = 失败：{ $message }
# $name 是 NetworkManager 的错误名。
network-failed-named = 失败（{ $name }）
network-couldnt-connect = 无法连接
network-no-address = 网络未分配地址
nfc-app = NFC
nfc-tag-title = NFC 标签
nfc-tag-empty = 标签里没有可显示的内容。
nfc-open = 打开
network-portal-app = Wi-Fi
network-portal-title = 登录 { $ssid }
network-portal-body = 该网络要求先登录才能上网。
network-portal-sign-in = 登录
wifi-enable-failed = 无法开启 Wi-Fi
wifi-disable-failed = 无法关闭 Wi-Fi
wifi-disconnect-failed = 无法断开 Wi-Fi
wifi-scan-failed = 无法扫描网络
wifi-unavailable = Wi-Fi 不可用
hotspot-failed = Wi-Fi 网卡无法启动热点

## 权限、推送、搜索与分享

permission-unknown = 未知权限
push-new = 新推送通知
# 搜索结果里应用名下方的一行。
search-native-app = 原生应用
search-marathon-app = Marathon 应用
share-not-taken = 应用未接收该分享

## 解锁

security-pin-empty = PIN 不能为空
security-password-empty = 密码不能为空
security-busy = 已有验证正在进行
security-bug-report-failed = 无法创建错误报告
security-bug-report-failed-because = 无法创建错误报告：{ $reason }
security-account-locked = 账户已锁定，请在 { $seconds } 秒后重试。
security-locked-for = 失败次数过多，已锁定 { $seconds } 秒。
security-try-again-in = 失败次数过多，请在 { $seconds } 秒后重试。
security-wrong-pin = PIN 错误
security-wrong-password = 密码错误
security-wrong-pin-left = PIN 错误（剩余 { $remaining } 次尝试机会）
security-wrong-password-left = 密码错误（剩余 { $remaining } 次尝试机会）
security-set-pin-password = 系统密码错误，无法设置快捷 PIN。
security-remove-pin-password = 系统密码错误，无法移除快捷 PIN。
security-startup-pin-change-failed = 无法更改开机解密数据的 PIN
security-startup-pin-off-failed = 无法关闭开机解密数据的 PIN
security-biometric-unsupported = 不支持该生物识别类型
security-cannot-erase = 此设备无法自行抹除
# $error 是系统自己给出的原因，为英文。
security-erase-unreachable = 无法连接抹除服务：{ $error }
security-erase-closed = 无法连接抹除服务：连接已关闭
remote-connection-on-failed = 无法开启远程连接
remote-connection-off-failed = 无法关闭远程连接

## 指纹识别器

fingerprint-unavailable = 指纹不可用
fingerprint-not-recognised = 指纹未识别
fingerprint-busy = 指纹传感器繁忙，请稍后再试。
fingerprint-start-failed = 指纹验证启动失败
fingerprint-retry-scan = 扫描质量差，请重试
fingerprint-too-short = 滑动太短，请重试
fingerprint-centre = 请把手指放在传感器中央再试
fingerprint-remove = 请抬起手指再试
fingerprint-too-many = 尝试次数过多，请输入 PIN。
fingerprint-pin-after-restart = 请输入 PIN，重启后首次需要输入。
fingerprint-needs-pin = 请先设置快捷 PIN：手指识别不了时用它解锁手机
fingerprint-enroll-failed = 无法添加指纹，请重试。
fingerprint-duplicate = 该手指已添加过
fingerprint-full = 传感器存不下更多指纹了
fingerprint-disconnected = 指纹传感器失去响应
fingerprint-delete-failed = 无法移除指纹

## 软件更新

# 通知的应用名。
update-app = 软件更新
update-open = 打开
update-download = 下载
update-later = 稍后
update-restart-now = 立即重启
update-tonight = 今晚
update-available-title = 有可用更新
update-available-body = Marathon { $version }
update-restart-title = 重启以完成更新
update-restart-tonight = Marathon { $version } 将在今晚充电时安装。
update-restart-ready = Marathon { $version } 已就绪。
update-rolled-back-title = Marathon { $version } 未能启动
# $previous 是回退到的版本。
update-rolled-back-body = 更新未能启动，Marathon 已回退到 { $previous }。
update-not-installed-title = Marathon { $version } 未能安装
# $previous 是手机留在的版本。
update-not-installed-space = 空间不足以放下它的启动文件，Marathon 留在 { $previous }。
update-not-installed-body = Marathon 留在 { $previous }，重启后再试。
update-updated-title = 已更新到 Marathon { $version }
update-updated-body = 点按查看更新内容。
update-installing = 正在安装更新
update-downloading = 正在下载更新
update-progress = Marathon OS { $version } · { $percent }%

## 天气

weather-timed-out = 超时
security-combo-pin = PIN 错误，触控板组合键未更改。
security-combo-store-failed = 触控板组合键无法保存。