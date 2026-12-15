-- For projects set up before OmniTill 2.0. Run once in the SQL Editor (safe to run again).
--
--   * Cash from room bills is counted when a shift is closed.
--   * A settled room bill records what was owed, not the notes the guest handed over.
--   * Signed-in users can no longer call internal functions such as audit() directly.

begin;

-- Who took the last payment, so the cash of a room bill is counted in that person's shift.
-- checkout_cash is negative when a deposit was paid back in cash.
alter table public.bookings add column if not exists checkout_shift_id uuid;
alter table public.bookings add column if not exists checkout_cash numeric(14, 2) not null default 0;
create index if not exists bookings_shift_idx on public.bookings (checkout_shift_id);

create or replace function public.bookings_guard() returns trigger
language plpgsql as $$
begin
  if (new.status is distinct from old.status
      or new.total_billed is distinct from old.total_billed
      or new.paid_total is distinct from old.paid_total
      or new.pay_method is distinct from old.pay_method
      or new.checked_in_at is distinct from old.checked_in_at
      or new.checked_out_at is distinct from old.checked_out_at
      or new.checkout_shift_id is distinct from old.checkout_shift_id
      or new.checkout_cash is distinct from old.checkout_cash)
     and coalesce(current_setting('omnitill.booking_rpc', true), '') <> '1' then
    raise exception 'Booking status can only be changed with check in, check out or cancel';
  end if;
  if old.status in ('checked_out', 'cancelled') then
    raise exception 'This booking is closed and cannot be edited';
  end if;
  return new;
end $$;

create or replace function public.close_shift(p_counted numeric, p_note text default '') returns jsonb
language plpgsql security definer set search_path = public as $$
declare s public.shifts; v_cash numeric; v_count int; v_total numeric; v_room numeric; v_expected numeric;
begin
  if not public.ot_has('cashier', 'manager', 'admin') then raise exception 'Not allowed' using errcode = '42501'; end if;
  if p_counted is null or p_counted < 0 then raise exception 'Counted cash is required'; end if;
  select * into s from public.shifts where user_id = auth.uid() and closed_at is null for update;
  if not found then raise exception 'There is no open shift'; end if;
  select coalesce(sum(total) filter (where method = 'cash'), 0), count(*), coalesce(sum(total), 0)
    into v_cash, v_count, v_total
    from public.sales where shift_id = s.id and status = 'paid';
  select coalesce(sum(checkout_cash), 0) into v_room from public.bookings where checkout_shift_id = s.id;
  v_expected := s.opening_cash + v_cash + v_room;
  update public.shifts set closed_at = now(), counted_cash = p_counted, expected_cash = v_expected, note = coalesce(p_note, '')
   where id = s.id;
  perform public.audit('shift_closed', s.id::text, jsonb_build_object('expected', v_expected, 'counted', p_counted));
  return jsonb_build_object('shift_id', s.id, 'opened_at', s.opened_at, 'opening_cash', s.opening_cash,
                            'cash_sales', v_cash, 'room_cash', v_room, 'orders', v_count, 'sales_total', v_total,
                            'expected', v_expected, 'counted', p_counted, 'variance', p_counted - v_expected);
end $$;

create or replace function public.booking_check_out(p_id uuid, p_method text default 'cash', p_paid numeric default null) returns jsonb
language plpgsql security definer set search_path = public as $$
declare b public.bookings; f jsonb; v_due numeric; v_paid numeric;
begin
  if not public.ot_has('cashier', 'manager', 'admin') then raise exception 'Not allowed' using errcode = '42501'; end if;
  perform set_config('omnitill.booking_rpc', '1', true);
  select * into b from public.bookings where id = p_id for update;
  if not found then raise exception 'Booking not found'; end if;
  if b.status = 'checked_out' then
    return jsonb_build_object('booking_id', b.id, 'already', true, 'total', b.total_billed, 'paid', b.paid_total);
  end if;
  if b.status <> 'checked_in' then raise exception 'Only a checked-in guest can check out'; end if;
  f := public.booking_folio(p_id);
  v_due := (f ->> 'due')::numeric;
  if p_method is null or p_method not in ('cash', 'qris', 'card', 'transfer') then raise exception 'Invalid payment method'; end if;
  v_paid := coalesce(p_paid, greatest(v_due, 0));
  if v_due > 0 and v_paid < v_due then raise exception 'The guest still owes % (received %)', v_due, v_paid; end if;
  update public.bookings
     set status = 'checked_out', checked_out_at = now(), total_billed = (f ->> 'total')::numeric,
         paid_total = (f ->> 'total')::numeric, pay_method = p_method,
         checkout_cash = case when p_method = 'cash' then v_due else 0 end,
         checkout_shift_id = (select id from public.shifts where user_id = auth.uid() and closed_at is null)
   where id = p_id;
  update public.rooms set housekeeping = 'dirty' where id = b.room_id;
  perform public.audit('booking_checked_out', p_id::text, f || jsonb_build_object('paid', v_paid, 'method', p_method));
  return f || jsonb_build_object('paid', v_paid, 'method', p_method, 'refund', greatest(-v_due, 0),
                                  'change', greatest(v_paid - greatest(v_due, 0), 0), 'already', false);
end $$;

-- Supabase lets signed-in users call every new function. Take that back, then allow only the list below.
-- Without this line anyone with an account could write false entries with audit().
revoke all on all functions in schema public from authenticated;
grant execute on function
  public.ot_role(), public.ot_has(text[]), public.money_scale(),
  public.open_shift(numeric), public.close_shift(numeric, text), public.checkout(jsonb), public.void_sale(uuid, text),
  public.stock_adjust(uuid, text, numeric, text, numeric),
  public.booking_create(uuid, text, text, int, date, date, numeric, numeric, text), public.booking_folio(uuid),
  public.booking_check_in(uuid), public.booking_check_out(uuid, text, numeric), public.booking_cancel(uuid, text),
  public.room_set_housekeeping(uuid, text), public.report_summary(date, date)
  to authenticated;

commit;
