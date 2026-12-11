// Router dạng hash, tự viết: chỉ có vài màn hình.
//   #/                 màn hình chính
//   #/review           ôn tập (thẻ lật, chọn nghĩa, gõ cách đọc)
//   #/quick            buổi 5 phút (Lingora Quick)
//   #/lessons          bài học: tạo theo cấp hoặc chủ đề
//   #/lesson/3         xem, sửa và thêm một bài vào lịch ôn
//   #/grammar          mẫu ngữ pháp theo cấp JLPT
//   #/grammar/12       một mẫu: giải thích, cần biết trước, dễ nhầm, bài tập
//   #/kanji/学         màn hình kanji
//   #/component/木     bản đồ thành phần
//   #/sources          nguồn dữ liệu và độ phủ
//   #/documents        tài liệu của sếp: nhập (dán chữ, tệp chữ, PDF) và danh sách
//   #/document/4       duyệt từ và mẫu rút từ một tài liệu
//   #/reading          đọc hiểu
//   #/profile          hồ sơ kỹ năng
//   #/onboarding       khảo sát mục tiêu, bài dò đầu vào (cũng dùng để đổi mục tiêu)
//   #/roadmap          lộ trình: mục tiêu, độ phủ, lỗ hổng, chặng, cột mốc, các bản trước
//   #/progress         tiến bộ: ba thẻ, lịch ô màu, chuỗi ngày, thành tựu, thời gian học
//   #/ai               Lingora Coach: lời hôm nay, đề xuất, tổng kết tuần, nhận định, trí nhớ
//   #/coach            cùng màn Lingora Coach (đường dẫn gọn cho thẻ ở màn Hôm nay)
//   #/ai-admin         Quản trị AI: kết nối, hàng đợi việc AI, thống kê, cài đặt model và effort
//   #/science          Khoa học đằng sau Lingora (phương pháp học app áp dụng, nguồn nghiên cứu)
//   #/science#<id>     như trên, cuộn tới thẻ phương pháp có id đó (chip «phương pháp» ở các màn)
//   #/ai-admin/failed  Quản trị AI, chỉ hiện việc lỗi (pending, running, done, failed)
//   #/ai/failed        đường dẫn cũ, mở Quản trị AI với bộ lọc đó

const AI_STATUSES = ['pending', 'running', 'done', 'failed'];

function decode(part) {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
}

export function parse(hash) {
  const raw = (hash || '').replace(/^#/, '');
  // Phần sau dấu # thứ hai là mỏ neo trong màn (như #/science#spaced-repetition).
  const hashAt = raw.indexOf('#');
  const anchor = hashAt >= 0 ? decode(raw.slice(hashAt + 1)) : '';
  const [name, arg] = (hashAt >= 0 ? raw.slice(0, hashAt) : raw).split('/').filter(Boolean).map(decode);
  switch (name) {
    case 'review':
      return { name: 'review' };
    case 'quick':
      return { name: 'quick' };
    case 'lessons':
      return { name: 'lessons' };
    case 'lesson':
      return /^\d+$/.test(arg ?? '') ? { name: 'lesson', id: Number(arg) } : { name: 'lessons' };
    case 'grammar':
      return /^\d+$/.test(arg ?? '') ? { name: 'grammar-item', id: Number(arg) } : { name: 'grammar' };
    case 'kanji':
      return arg ? { name: 'kanji', ch: arg } : { name: 'home' };
    case 'component':
      return arg ? { name: 'component', ch: arg } : { name: 'home' };
    case 'sources':
      return { name: 'sources' };
    case 'documents':
      return { name: 'documents' };
    case 'document':
      return /^\d+$/.test(arg ?? '') ? { name: 'document', id: Number(arg) } : { name: 'documents' };
    case 'reading':
      return { name: 'reading' };
    case 'profile':
      return { name: 'profile' };
    case 'onboarding':
      return { name: 'onboarding' };
    case 'roadmap':
      return { name: 'roadmap' };
    case 'progress':
      return { name: 'progress' };
    case 'science':
      return { name: 'science', anchor };
    case 'coach':
      return { name: 'ai' };
    case 'ai':
      return AI_STATUSES.includes(arg) ? { name: 'ai-admin', status: arg } : { name: 'ai' };
    case 'ai-admin':
      return { name: 'ai-admin', status: AI_STATUSES.includes(arg) ? arg : '' };
    default:
      return { name: 'home' };
  }
}

export function href(name, arg) {
  return `#/${name}${arg ? `/${encodeURIComponent(arg)}` : ''}`;
}
