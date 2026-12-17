// Phần trình bày của màn Hôm nay: chọn lời hero và hành động chính theo trạng thái trong ngày,
// dựng danh sách «Kế hoạch hôm nay», dòng mục tiêu. Không tính số liệu nghiệp vụ (máy chủ tính;
// `levels`, `blocks`, `minutes_left` đều lấy từ /today). Kiểm bằng `node --test`.

import { daysUntil, examCountdown } from './dash-view.js';
import { curriculumOf } from './lesson-intro.js';

/** Tên gọn của mục tiêu: «JLPT N2». */
export function goalName(goal) {
  if (!goal) return '';
  if (goal.kind === 'jlpt') return goal.target_level ? `JLPT N${goal.target_level}` : 'JLPT';
  if (goal.kind === 'documents') return 'Đọc tài liệu';
  return 'Học đều mỗi ngày';
}

/** «DD/MM/YYYY» từ 'YYYY-MM-DD'; sai dạng thì rỗng. */
function vnDate(day) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day ?? '');
  return m ? `${m[3]}/${m[2]}/${m[1]}` : '';
}

/**
 * Dòng mục tiêu gọn: { name, countdown, examDate }. `countdown` rỗng nếu không có ngày thi.
 * `today` là 'YYYY-MM-DD' theo giờ máy.
 */
export function goalLine(goal, today) {
  if (!goal) return null;
  const days = goal.exam_date ? daysUntil(goal.exam_date, today) : null;
  return { name: goalName(goal), countdown: examCountdown(days), examDate: vnDate(goal.exam_date) };
}

const isDueBlock = (b) => b.key === 'review' || b.key === 'gaps';

/** Số thẻ còn lại của một khối. */
export function left(b) {
  return Math.max(0, (b.total ?? 0) - (b.done_count ?? 0));
}

/** Khối ôn đến hạn / lấp lỗ hổng còn việc (đầu tiên), nếu có. */
export function dueBlock(today) {
  return (today?.blocks ?? []).find((b) => isDueBlock(b) && !b.done) ?? null;
}

/** Khối học mới còn việc, nếu có. */
export function newBlock(today) {
  return (today?.blocks ?? []).find((b) => b.key === 'new' && !b.done) ?? null;
}

/**
 * Lời hero và hành động chính.
 * - chưa xong buổi 5 phút: «Chỉ 5 phút thôi.» → Bắt đầu (Quick);
 * - đã xong 5 phút, còn việc trong kế hoạch: nói còn gì, nút chính là ôn thẻ đến hạn / học mới;
 * - đã đạt mục tiêu: «Hôm nay đã đủ.», nút chính là học thêm 5 phút.
 * Trả { key, title, sub, primary: {label, href}, secondary: {label, href}|null, meta }.
 */
/**
 * Phương pháp mà nút chính của thẻ Hôm nay thật sự mở: gói 5 phút (Quick) là “Quy tắc 5 phút”;
 * ôn thẻ đến hạn hay học thẻ mới ở màn Ôn tập là lịch ôn ngắt quãng. Không có nút chính thì không có.
 */
export function heroMethod(hero) {
  const href = hero?.primary?.href ?? '';
  if (!href) return null;
  return href.startsWith('#/quick') ? 'five-minute-rule' : 'spaced-repetition';
}

/**
 * Tiêu đề khi đã xong buổi Lingora Quick: nói số phút thật đã học hôm nay (cùng nguồn với dòng
 * «Đã học x/y phút»), không nói «5 phút» dễ đọc nhầm là tổng thời gian.
 */
export function studiedTitle(today) {
  const m = Math.max(0, Number(today?.studied_minutes) || 0);
  return m > 0 ? `Hôm nay sếp đã học ${m} phút.` : 'Đã xong buổi học ngắn hôm nay.';
}

export function heroOf(today, goal) {
  const name = goalName(goal);
  const quick = { label: 'Bắt đầu học', href: '#/quick' };
  const levels = today?.levels ?? {};
  // Phần bắt buộc xong hết lúc này (máy chủ tính `plan_done`); bản cũ không có thì theo mức của ngày.
  const planDone = today?.plan_done ?? Boolean(levels.goal);
  if (levels.goal && !planDone) {
    // Đã đạt mục tiêu lúc trước nhưng thẻ đến hạn mới phát sinh: còn việc bắt buộc, chưa nói «đã đủ».
    const due = dueBlock(today);
    const mins = today?.minutes_left > 0 ? `, khoảng ${today.minutes_left} phút` : '';
    return {
      key: 'almost',
      title: 'Sắp xong kế hoạch hôm nay rồi!',
      sub: due ? `Còn ${left(due)} thẻ đến hạn${mins} là xong phần bắt buộc hôm nay.` : `Còn một chút${mins} là xong phần bắt buộc hôm nay.`,
      primary: { label: due ? `Ôn ${left(due)} thẻ đến hạn` : 'Tiếp tục', href: due?.link || '#/review' },
      secondary: null,
      meta: '',
    };
  }
  if (planDone && levels.goal) {
    // Xong mọi việc bắt buộc nhưng chưa đủ số phút đã đặt: không nói «đã đủ» cạnh dòng «Đã học 4/30 phút».
    const line = studyLine(today);
    if (line && line.pct != null && line.pct < 1) {
      return {
        key: 'goal',
        title: 'Đã xong phần chính hôm nay.',
        sub: `${line.text}. Sếp muốn học thêm thì tiếp tục, dừng ở đây cũng được.`,
        primary: { label: 'Học thêm 5 phút', href: '#/quick' },
        secondary: null,
        meta: '',
      };
    }
    return {
      key: 'goal',
      title: 'Hôm nay đã đủ.',
      sub: 'Sếp đã đạt mục tiêu hôm nay. Dừng tại đây cũng là một thành công.',
      primary: { label: 'Học thêm 5 phút', href: '#/quick' },
      secondary: null,
      meta: '',
    };
  }
  if (levels.rhythm) {
    const due = dueBlock(today);
    const fresh = newBlock(today);
    const mins = today?.minutes_left > 0 ? ` Còn khoảng ${today.minutes_left} phút để đạt mục tiêu hôm nay.` : '';
    if (due) {
      return {
        key: 'continue-due',
        title: studiedTitle(today),
        sub: `Muốn đi tiếp?${mins || ' Còn thẻ đến hạn đang chờ sếp.'}`,
        primary: { label: `Ôn ${left(due)} thẻ đến hạn`, href: due.link || '#/review' },
        secondary: { label: 'Học thêm 5 phút', href: '#/quick' },
        meta: '',
      };
    }
    if (fresh) {
      return {
        key: 'continue-new',
        title: studiedTitle(today),
        sub: `Muốn đi tiếp?${mins || ' Còn bài mới trong kế hoạch.'}`,
        primary: { label: `Học ${left(fresh)} thẻ mới`, href: fresh.link || '#/review' },
        secondary: { label: 'Học thêm 5 phút', href: '#/quick' },
        meta: '',
      };
    }
    return {
      key: 'done-quick',
      title: studiedTitle(today),
      sub: 'Thêm một bước tiến. Muốn học tiếp thì cứ bắt đầu thêm 5 phút nữa.',
      primary: { label: 'Học thêm 5 phút', href: '#/quick' },
      secondary: null,
      meta: '',
    };
  }
  // Có kiến thức mới hôm nay: mời vào bài học (giới thiệu rồi mới luyện); Lingora Quick là lối ôn nhanh.
  const cur = curriculumOf(today);
  if (cur && newBlock(today)) {
    const mins = today?.minutes_left > 0 ? ` · khoảng ${today.minutes_left} phút` : '';
    return {
      key: 'lesson',
      brand: 'Bài học hôm nay',
      title: `${cur.title}.`,
      sub: `Em giới thiệu từng kiến thức mới trước, rồi mình mới luyện và kiểm tra. Hôm nay có ${cur.counts}.`,
      primary: { label: `Bắt đầu bài học hôm nay${mins}`, href: newBlock(today).link || '#/review' },
      secondary: { label: 'Chỉ có 5 phút? Ôn nhanh', href: '#/quick' },
      meta: 'Làm tới đâu lưu tới đó, dừng lúc nào cũng được.',
    };
  }
  // Chỉ còn thẻ đến hạn: nút nói đúng số thẻ, không mở gói 5 phút cả chục câu khi chỉ còn một thẻ.
  const due = dueBlock(today);
  if (due && !newBlock(today)) {
    const mins = today?.minutes_left > 0 ? `, khoảng ${today.minutes_left} phút` : '';
    return {
      key: 'due',
      title: `Hôm nay có ${left(due)} thẻ đến hạn.`,
      sub: `Ôn xong${mins} là đủ phần bắt buộc hôm nay.`,
      primary: { label: `Ôn ${left(due)} thẻ đến hạn`, href: due.link || '#/review' },
      secondary: { label: 'Chỉ có 5 phút? Ôn nhanh', href: '#/quick' },
      meta: 'Làm tới đâu lưu tới đó, dừng lúc nào cũng được.',
    };
  }
  return {
    key: 'start',
    title: 'Chỉ 5 phút thôi.',
    sub: name ? `Mỗi ngày một chút để tới ${name}. Câu đã soạn sẵn, vào là học ngay.` : 'Chưa đặt mục tiêu cũng không sao: học thử 5 phút trước.',
    primary: quick,
    secondary: null,
    meta: 'Làm tới đâu lưu tới đó, dừng lúc nào cũng được.',
  };
}

/**
 * «4 từ, 2 chữ Hán và 1 mẫu»: số mục (không phải số thẻ) theo loại. Rỗng khi không có số nào.
 * Một từ có hai thẻ (nghĩa, cách đọc) nên số thẻ không bằng số từ.
 */
export function newItemsLabel(items) {
  if (!items) return '';
  const bits = [];
  if (items.words > 0) bits.push(`${items.words} từ`);
  if (items.kanji > 0) bits.push(`${items.kanji} chữ Hán`);
  if (items.grammar > 0) bits.push(`${items.grammar} mẫu`);
  if (bits.length <= 1) return bits[0] ?? '';
  const last = bits.pop();
  return `${bits.join(', ')} và ${last}`;
}

/**
 * Các hàng của «Kế hoạch hôm nay»: từng khối của máy chủ với số thẻ thật. Lingora Quick không phải một
 * việc trong danh sách: nó là cách bắt đầu nhanh, tự lấy câu từ các khối này (tính trùng thời gian nếu
 * đứng riêng). Khối «Học mới» nói rõ số mục theo loại.
 * Mỗi hàng { key, title, meta, done, href, optional }.
 */
export function planRows(today) {
  if (!today) return [];
  const rows = [];
  for (const b of today.blocks ?? []) {
    const parts = [];
    if (b.key === 'reading') parts.push(b.done ? 'Đã đọc' : 'Một bài ngắn');
    else if (b.done) parts.push(`Xong ${b.total} thẻ`);
    else parts.push(b.done_count > 0 ? `Đã làm ${b.done_count}/${b.total} thẻ` : `${b.total} thẻ`);
    if (b.key === 'new') {
      const kinds = newItemsLabel(today.new_items);
      if (kinds) parts.push(kinds);
    }
    // Khối học mới: thời gian gồm cả phần giới thiệu từng mục trước khi hỏi (C1), không chỉ trả lời thẻ.
    if (!b.done && b.minutes > 0) parts.push(b.key === 'new' ? `khoảng ${b.minutes} phút, gồm phần giới thiệu` : `khoảng ${b.minutes} phút`);
    if (!b.required && !b.done) parts.push('không bắt buộc');
    rows.push({ key: b.key, title: b.title, meta: parts.join(' · '), done: Boolean(b.done), href: b.link, optional: !b.required });
  }
  return rows;
}

/**
 * Dòng dưới danh sách kế hoạch: thời gian ước tính để xong phần bắt buộc (khác với thời gian còn
 * thiếu để đạt mục tiêu số phút, xem `studyLine`); rỗng khi không có gì để nói.
 */
export function planHint(today) {
  if (!today) return '';
  const done = today.plan_done ?? Boolean(today.levels?.goal);
  if (done) return 'Đã xong phần bắt buộc hôm nay.';
  if (today.minutes_left > 0) return `Còn khoảng ${today.minutes_left} phút để hoàn thành phần bắt buộc.`;
  return '';
}

/**
 * Tiến độ phần bắt buộc { done, total } (bài đọc và lô «Học thêm» không tính, để xong phần bắt buộc
 * là đủ, không bị kéo xuống 75% vì một việc không bắt buộc). Máy chủ cũ không gửi thì đếm từ khối.
 */
export function planProgress(today) {
  if (!today) return { done: 0, total: 0 };
  if (Number.isFinite(today.required_total)) return { done: today.required_done ?? 0, total: today.required_total };
  const req = (today.blocks ?? []).filter((b) => b.required);
  return { done: req.filter((b) => b.done).length, total: req.length };
}

/**
 * Thời gian đã học hôm nay so với số phút mục tiêu: { text, note, pct } (pct 0–1, null khi chưa có
 * mục tiêu). `note` nói còn bao nhiêu phút để đạt mục tiêu thời gian. Số phút là ngân sách, không phải
 * nhiệm vụ: đạt mục tiêu ngày vẫn tính theo các khối bắt buộc.
 */
export function studyLine(today) {
  if (!today || today.studied_minutes == null) return null;
  const done = Math.max(0, Number(today.studied_minutes) || 0);
  const goal = Number(today.goal_minutes);
  if (!Number.isFinite(goal) || goal <= 0) {
    return done > 0 ? { text: `Đã học ${done} phút hôm nay`, note: '', pct: null } : null;
  }
  const server = Number(today.goal_minutes_left);
  const left = Number.isFinite(server) && today.goal_minutes_left != null ? Math.max(0, server) : Math.max(0, goal - done);
  const note = left > 0 ? `còn ${left} phút để đạt mục tiêu thời gian` : 'đã đạt mục tiêu thời gian';
  return { text: `Đã học ${done}/${goal} phút`, note, pct: Math.min(1, done / goal) };
}

/**
 * Ba tầng lý do của «Kế hoạch hôm nay»: câu tóm tắt (luôn thấy), các dòng lý do (mở ra), chi tiết điểm
 * của từng bài (mở thêm). { summary, lines, picks: [{ ...pick, parts: [{ label, points }], total }] }.
 */
export function reasonsOf(today) {
  if (!today) return { summary: '', lines: [], picks: [] };
  const picks = (today.picks ?? []).map((p) => {
    const parts = Array.isArray(p.score?.parts) ? p.score.parts.filter((s) => s && s.label) : [];
    return { ...p, parts: parts.map((s) => ({ label: s.label, points: Number(s.points) || 0 })), total: Number(p.score?.total) || 0 };
  });
  return { summary: (today.why_summary ?? '').trim(), lines: today.why ?? [], picks };
}

/** Thẻ «Tiếp nối từ buổi trước» từ brief của Coach: { when, items } hoặc null khi không có mục nào. */
export function followupOf(brief) {
  const f = brief?.followup;
  if (!f || !Array.isArray(f.items) || f.items.length === 0) return null;
  return { when: f.when || 'buổi trước', items: f.items };
}
