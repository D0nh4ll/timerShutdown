export interface TimezoneCity {
  id: string;
  offsetHours: number;
  utcLabel: string;
  cities: string;
  region: string;
  lon: number;
  lat: number;
}

export const TIMEZONE_CITIES: TimezoneCity[] = [
  { id: "utc+8", offsetHours: 8, utcLabel: "UTC+8", cities: "北京 · 上海 · 香港 · 台北 · 新加坡", region: "东亚 / 东南亚", lon: 116.4, lat: 39.9 },
  { id: "utc+9", offsetHours: 9, utcLabel: "UTC+9", cities: "东京 · 大阪 · 首尔 · 平壤", region: "东亚", lon: 139.7, lat: 35.7 },
  { id: "utc+10", offsetHours: 10, utcLabel: "UTC+10", cities: "悉尼 · 墨尔本 · 布里斯班", region: "大洋洲", lon: 151.2, lat: -33.9 },
  { id: "utc+12", offsetHours: 12, utcLabel: "UTC+12", cities: "奥克兰 · 惠灵顿 · 斐济", region: "大洋洲", lon: 174.8, lat: -36.8 },
  { id: "utc+7", offsetHours: 7, utcLabel: "UTC+7", cities: "曼谷 · 河内 · 雅加达", region: "东南亚", lon: 100.5, lat: 13.7 },
  { id: "utc+5.5", offsetHours: 5.5, utcLabel: "UTC+5:30", cities: "新德里 · 孟买 · 班加罗尔", region: "南亚", lon: 77.2, lat: 28.6 },
  { id: "utc+4", offsetHours: 4, utcLabel: "UTC+4", cities: "迪拜 · 阿布扎比 · 巴库", region: "西亚", lon: 55.3, lat: 25.3 },
  { id: "utc+3", offsetHours: 3, utcLabel: "UTC+3", cities: "莫斯科 · 伊斯坦布尔 · 利雅得", region: "欧亚 / 中东", lon: 37.6, lat: 55.8 },
  { id: "utc+2", offsetHours: 2, utcLabel: "UTC+2", cities: "开罗 · 雅典 · 约翰内斯堡", region: "东欧 / 非洲", lon: 31.2, lat: 30.0 },
  { id: "utc+1", offsetHours: 1, utcLabel: "UTC+1", cities: "巴黎 · 柏林 · 罗马 · 马德里", region: "中欧 / 西欧", lon: 2.3, lat: 48.9 },
  { id: "utc+0", offsetHours: 0, utcLabel: "UTC+0", cities: "伦敦 · 都柏林 · 里斯本", region: "西欧", lon: -0.1, lat: 51.5 },
  { id: "utc-3", offsetHours: -3, utcLabel: "UTC-3", cities: "圣保罗 · 布宜诺斯艾利斯", region: "南美洲", lon: -46.6, lat: -23.5 },
  { id: "utc-5", offsetHours: -5, utcLabel: "UTC-5", cities: "纽约 · 多伦多 · 迈阿密", region: "北美东部", lon: -74.0, lat: 40.7 },
  { id: "utc-6", offsetHours: -6, utcLabel: "UTC-6", cities: "芝加哥 · 墨西哥城 · 休斯顿", region: "北美中部", lon: -87.6, lat: 41.9 },
  { id: "utc-7", offsetHours: -7, utcLabel: "UTC-7", cities: "丹佛 · 凤凰城 · 卡尔加里", region: "北美山地", lon: -104.9, lat: 39.7 },
  { id: "utc-8", offsetHours: -8, utcLabel: "UTC-8", cities: "洛杉矶 · 旧金山 · 温哥华", region: "北美西部", lon: -118.2, lat: 34.1 },
];

export const CONTINENT_POLYGONS: Array<Array<[number, number]>> = [
  [[-168, 65], [-140, 70], [-95, 72], [-55, 52], [-75, 42], [-82, 25], [-98, 18], [-105, 20], [-124, 40], [-135, 57], [-162, 56]],
  [[-52, 60], [-42, 82], [-18, 81], [-25, 68], [-44, 60]],
  [[-80, 10], [-62, 11], [-35, -6], [-40, -23], [-58, -38], [-68, -54], [-75, -45], [-72, -18], [-81, -4]],
  [[-10, 36], [-9, 44], [2, 51], [10, 56], [25, 70], [42, 68], [52, 55], [40, 43], [26, 38], [15, 38], [5, 43], [-5, 36]],
  [[-17, 15], [-5, 35], [12, 37], [33, 31], [43, 12], [51, 12], [40, -10], [32, -28], [18, -35], [12, -16], [8, 4], [-8, 5]],
  [[28, 42], [42, 43], [55, 68], [105, 74], [170, 66], [160, 54], [140, 45], [128, 35], [120, 23], [108, 12], [102, 2], [96, 16], [80, 8], [68, 24], [55, 25], [36, 32]],
  [[114, -22], [130, -12], [143, -11], [153, -27], [148, -38], [136, -35], [115, -34]],
  [[130, 32], [140, 36], [145, 44], [141, 44], [135, 35]],
];
