// Router dạng hash, tự viết: chỉ có vài màn hình.
//   #/                 màn hình chính
//   #/review           ôn thẻ lật
//   #/kanji/学         màn hình kanji
//   #/component/木     bản đồ thành phần
//   #/sources          nguồn dữ liệu và độ phủ

function decode(part) {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
}

export function parse(hash) {
  const raw = (hash || '').replace(/^#/, '');
  const [name, arg] = raw.split('/').filter(Boolean).map(decode);
  switch (name) {
    case 'review':
      return { name: 'review' };
    case 'kanji':
      return arg ? { name: 'kanji', ch: arg } : { name: 'home' };
    case 'component':
      return arg ? { name: 'component', ch: arg } : { name: 'home' };
    case 'sources':
      return { name: 'sources' };
    default:
      return { name: 'home' };
  }
}

export function href(name, arg) {
  return `#/${name}${arg ? `/${encodeURIComponent(arg)}` : ''}`;
}
