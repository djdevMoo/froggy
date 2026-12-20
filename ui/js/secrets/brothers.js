// Troy and Michael, as frogs.

/** Ribs, whiskers and hairs: `n` short strokes from a function of 0..1. */
const strokes = (n, line) => Array.from({ length: n }, (_, i) => line(i / (n - 1), i)).join('');

const eye = (x, y, iris) => `<g class="blink"><circle cx="${x}" cy="${y}" r="19" fill="#fff"/><circle cx="${x}" cy="${y + 2}" r="11.500" fill="${iris}"/><circle cx="${x}" cy="${y + 2}" r="7.500" fill="#14181c"/><circle cx="${x + 4}" cy="${y - 3}" r="3.600" fill="#fff"/></g>`;

const head = (skin) => `<circle cx="61" cy="68" r="31" fill="${skin}"/><circle cx="139" cy="68" r="31" fill="${skin}"/><ellipse cx="100" cy="104" rx="84" ry="50" fill="${skin}"/>`;
const cheeks = '<ellipse cx="32" cy="112" rx="10" ry="6" fill="#ff8ea6" opacity=".75"/><ellipse cx="168" cy="112" rx="10" ry="6" fill="#ff8ea6" opacity=".75"/>';
const nostrils = '<circle cx="93" cy="97" r="2.200" fill="#1d4a2c" opacity=".7"/><circle cx="107" cy="97" r="2.200" fill="#1d4a2c" opacity=".7"/>';
const hands = (skin) => [62, 138].map((x) => `<g fill="${skin}"><ellipse cx="${x}" cy="211" rx="17" ry="9"/><circle cx="${x - 13}" cy="215" r="5.500"/><circle cx="${x}" cy="217" r="5.500"/><circle cx="${x + 13}" cy="215" r="5.500"/></g>`).join('');
const wrap = (body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 224" aria-hidden="true">${body}</svg>`;

export function troy() {
  const skin = '#7ccf5f';
  const beard = '#5d3d28', dark = '#432a1b', light = '#86603f';
  return wrap(`
  <defs>
    <clipPath id="t-jacket"><path d="M26 218C26 172 52 150 100 150S174 172 174 218Z"/></clipPath>
    <pattern id="t-grid" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(6)"><path d="M9 0H0V9" fill="none" stroke="#8d95a3" stroke-width=".9"/></pattern>
  </defs>
  <g clip-path="url(#t-jacket)">
    <path d="M20 140H180V224H20Z" fill="#1b1d25"/><path d="M20 140H180V224H20Z" fill="url(#t-grid)" opacity=".75"/>
    <path d="M20 140H74L48 190 20 204Z" fill="#6c7079"/><path d="M180 140H126L152 190 180 204Z" fill="#6c7079"/>
    <path d="M20 140H56L36 172 20 182Z" fill="#17181d"/><path d="M180 140H144L164 172 180 182Z" fill="#17181d"/>
    <path d="M76 150 49 190 20 205M124 150 151 190 180 205" fill="none" stroke="#f3f3ee" stroke-width="2.600"/>
    <path d="M86 150H114L108 224H92Z" fill="#9aa1a6"/><path d="M86 150 92 224M114 150 108 224" stroke="#08090b" stroke-width="3"/>
  </g>
  ${hands(skin)}
  ${head(skin)}
  ${eye(61, 76, '#8fa3ab')}${eye(139, 76, '#8fa3ab')}
  ${cheeks}${nostrils}
  <!-- beard: up the jaw to the hat, full and rounded at the chin -->
  <path d="M17 92C20 104 30 117 46 119 58 120 64 111 78 106 90 102 95 104 100 107 105 104 110 102 122 106 136 111 142 120 154 119 170 117 180 104 183 92 189 118 182 146 164 164 150 179 128 190 100 190S50 179 36 164C18 146 11 118 17 92Z" fill="${beard}"/>
  <g fill="none" stroke-linecap="round">
    ${strokes(17, (t, i) => `<path d="M${26 + t * 148} ${128 + Math.sin(t * Math.PI) * 14}q${(t - 0.5) * 14} 14 ${(t - 0.5) * 8} ${25 + Math.sin(t * Math.PI) * 17}" stroke="${i % 3 ? dark : light}" stroke-width="2" opacity=".75"/>`)}
    ${strokes(10, (t, i) => `<path d="M${52 + t * 96} ${142 + Math.sin(t * Math.PI) * 10}q${(t - 0.5) * 10} 10 ${(t - 0.5) * 5} 22" stroke="${i % 2 ? light : dark}" stroke-width="1.700" opacity=".7"/>`)}
  </g>
  <path d="M78 123Q100 134 122 123 117 135 100 135T78 123Z" fill="#e08a8f"/><path d="M78 123Q100 131 122 123" fill="none" stroke="#7c3b40" stroke-width="2" stroke-linecap="round"/>
  <!-- moustache -->
  <path d="M100 106C90 101 72 106 62 124 76 126 92 124 100 117 108 124 124 126 138 124 128 106 110 101 100 106Z" fill="${dark}"/>
  ${strokes(9, (t) => `<path d="M${72 + t * 56} ${113 - Math.sin(t * Math.PI) * 3}l${(t - 0.5) * 9} 8" stroke="${light}" stroke-width="1.500" stroke-linecap="round" opacity=".65"/>`)}
  <!-- beanie -->
  <path d="M26 54C28 16 60 1 100 1S172 16 174 54Z" fill="#f1ead8"/>
  ${strokes(17, (t) => `<path d="M${34 + t * 132} 50Q${46 + t * 108} 18 ${78 + t * 44} 3" fill="none" stroke="#d9cfb8" stroke-width="1.500"/>`)}
  <path d="M20 47C20 38 27 35 36 34 78 28 122 28 164 34 173 35 180 38 180 47V56C180 64 173 64 165 62 122 55 78 55 35 62 27 64 20 64 20 56Z" fill="#faf5e7"/>
  ${strokes(27, (t) => `<path d="M${27 + t * 146} ${39 - Math.sin(t * Math.PI) * 6}v${20 - Math.sin(t * Math.PI) * 1.5}" stroke="#ddd3bd" stroke-width="1.500" stroke-linecap="round"/>`)}
  <g transform="rotate(2 100 27)"><rect x="84" y="13" width="32" height="27" rx="2" fill="#a3a7ae" stroke="#858a92" stroke-dasharray="2 1.500"/><circle cx="100" cy="24" r="6.500" fill="#d9822b"/><path d="M91 35h18" stroke="#7c3b40" stroke-width="2.400" stroke-linecap="round"/></g>
  <!-- glasses -->
  <g stroke="#111317" stroke-width="5.500" stroke-linejoin="round">
    <path d="M34 57Q61 51 89 59 91 86 79 96 61 101 43 96 33 86 34 57Z" fill="#ffd9a0" fill-opacity=".16"/><path d="M166 57Q139 51 111 59 109 86 121 96 139 101 157 96 167 86 166 57Z" fill="#ffd9a0" fill-opacity=".16"/>
    <path d="M89 64Q100 58 111 64M34 60 20 62M166 60 180 62" fill="none" stroke-linecap="round"/>
  </g>
  <path d="M44 64l12-3M122 64l12-3" stroke="#fff" stroke-width="2.500" stroke-linecap="round" opacity=".7"/>`);
}

export function michael() {
  const skin = '#3fc7c0';
  const hair = '#4a3526';
  return wrap(`
  <defs>
    <clipPath id="m-shirt"><path d="M24 218C24 172 52 150 100 150S176 172 176 218Z"/></clipPath>
    <clipPath id="m-head"><circle cx="61" cy="68" r="31"/><circle cx="139" cy="68" r="31"/><ellipse cx="100" cy="104" rx="84" ry="50"/><path d="M33 66C32 26 62 10 100 10S168 26 167 66V92H33Z"/></clipPath>
  </defs>
  <g clip-path="url(#m-shirt)">
    <path d="M20 140H180V224H20Z" fill="#1c1c20"/>
    <path d="M46 176 40 224M154 176 160 224" stroke="#0c0c0e" stroke-width="2.500" fill="none"/>
    <!-- a faded print -->
    <g fill="none" stroke="#b9bcc2" opacity=".8"><path d="M58 208Q100 176 142 208" stroke-width="9" stroke-dasharray="5.500 3"/><circle cx="100" cy="224" r="18" stroke-width="3"/></g>
  </g>
  <path d="M70 152Q100 172 130 152" fill="${skin}"/><path d="M68 152Q100 175 132 152" fill="none" stroke="#0c0c0e" stroke-width="3.500"/>
  ${hands(skin)}
  <path d="M33 66C32 26 62 10 100 10S168 26 167 66V92H33Z" fill="${skin}"/>
  ${head(skin)}
  <!-- buzz cut, higher at the temples -->
  <g clip-path="url(#m-head)">
    <path d="M20 88C28 74 34 62 40 50 48 37 60 33 72 35 84 38 90 41 100 41S116 38 128 35C140 33 152 37 160 50 166 62 172 74 180 88V4H20Z" fill="${hair}" opacity=".72"/>
    ${strokes(54, (t, i) => `<path d="M${36 + t * 128} ${[19, 26, 33][i % 3] + (t - 0.5) ** 2 * 78}l${(t - 0.5) * 3} -3.500" stroke="#2c1e14" stroke-width="1.300" stroke-linecap="round" opacity=".7"/>`)}
  </g>
  ${eye(61, 78, '#7a6a4c')}${eye(139, 78, '#7a6a4c')}
  ${cheeks}${nostrils}
  <!-- those eyebrows -->
  <path d="M39 56Q56 43 80 48M161 56Q144 43 120 48" fill="none" stroke="#38271b" stroke-width="6" stroke-linecap="round"/>
  <!-- short beard, fuller at the chin -->
  <path d="M20 112C28 134 52 148 100 148S172 134 180 112C178 138 148 156 100 156S22 138 20 112Z" fill="${hair}" opacity=".5"/>
  <path d="M64 134C74 141 88 135 100 135S126 141 136 134C135 152 121 163 100 163S65 152 64 134Z" fill="${hair}"/>
  <path d="M100 131l-6 8h12Z" fill="${hair}"/>
  ${strokes(13, (t) => `<path d="M${72 + t * 56} ${143 + Math.sin(t * Math.PI) * 2}q${(t - 0.5) * 5} 6 ${(t - 0.5) * 3} ${6 + Math.sin(t * Math.PI) * 7}" fill="none" stroke="${t * 12 % 2 < 1 ? '#7a5a41' : '#2c1e14'}" stroke-width="1.500" stroke-linecap="round" opacity=".7"/>`)}
  <path d="M62 117Q100 143 138 117" fill="none" stroke="#8e3f49" stroke-width="4.500" stroke-linecap="round"/>
  <path d="M100 109C90 105 74 108 62 118 60 121 63 123 66 121 78 116 90 117 100 115 110 117 122 116 134 121 137 123 140 121 138 118 126 108 110 105 100 109Z" fill="${hair}"/>
  <!-- slim half-rim glasses -->
  <g fill="none" stroke="#1a2030" stroke-linejoin="round" stroke-linecap="round">
    <path d="M35 64 88 68Q88 88 80 95L47 94Q37 86 35 64Z" fill="#dff2ff" fill-opacity=".14" stroke-width="2"/><path d="M165 64 112 68Q112 88 120 95L153 94Q163 86 165 64Z" fill="#dff2ff" fill-opacity=".14" stroke-width="2"/>
    <path d="M34 63 88 67.500M166 63 112 67.500" stroke-width="5"/><path d="M88 70Q100 65 112 70M34 63 18 66M166 63 182 66" stroke-width="3.200"/>
  </g>
  <path d="M46 71l9 1M124 72l9-1" stroke="#fff" stroke-width="2.200" stroke-linecap="round" opacity=".7"/>
  <!-- silver chain with a bar -->
  <path d="M66 158Q78 184 100 193 122 184 134 158" fill="none" stroke="#7f868f" stroke-width="3.600"/><path d="M66 158Q78 184 100 193 122 184 134 158" fill="none" stroke="#eef1f4" stroke-width="2.400" stroke-dasharray="3 2"/>
  <rect x="97.500" y="192" width="5" height="19" rx="1.500" fill="#d8dde2" stroke="#7f868f"/>`);
}
