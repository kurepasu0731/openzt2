use bevy::{ecs::lifecycle::Despawn, platform::collections::HashSet, prelude::*};

use openzt2_zoo_state::guests::guest_simulation_types::Guest;
use openzt2_zoo_state::guests::guest_simulation_types::GuestDeparted;

use super::{
    facility_economy_types::{Inventory, ServiceFacility},
    service_capacity_and_inventory_release::release_service_capacity_and_settle_reserved_inventory,
    service_types::{ServicePaymentInFlight, ServiceProgress, ServiceReservation},
};

/// A direct entity despawn bypasses the normal departure message. The
/// reservation is still readable during the Despawn lifecycle event.
/// Normal completion/cancellation removes it first, so this is not a second
/// release on those paths.
pub(super) fn release_service_on_customer_despawn(
    event: On<Despawn<ServiceReservation>>,
    customers: Query<(&ServiceReservation, Option<&ServicePaymentInFlight>)>,
    mut facilities: Query<(&mut ServiceFacility, Option<&mut Inventory>)>,
    mut commands: Commands,
) {
    let Ok((reservation, payment)) = customers.get(event.entity) else {
        return;
    };
    release_service_capacity_and_settle_reserved_inventory(*reservation, false, &mut facilities);
    if let Some(payment) = payment {
        if payment.0 != event.entity {
            commands.entity(payment.0).try_despawn();
        }
    }
}

pub(crate) fn cancel_services_for_departed_guests_and_missing_facilities(
    customers: Query<(Entity, &ServiceReservation, Option<&ServicePaymentInFlight>)>,
    mut facilities: Query<(&mut ServiceFacility, Option<&mut Inventory>)>,
    mut departed_guests: MessageReader<GuestDeparted>,
    mut removed_guest_components: RemovedComponents<Guest>,
    mut commands: Commands,
) {
    // Both message streams may report the same customer before deferred
    // component removals land. Release its capacity and stock only once.
    let mut cancelled = HashSet::new();
    let departures = departed_guests.read().map(|departure| departure.guest)
        .chain(removed_guest_components.read());
    for customer in departures {
        if !cancelled.insert(customer) {
            continue;
        }
        let Ok((_, reservation, payment)) = customers.get(customer) else {
            continue;
        };
        release_service_capacity_and_settle_reserved_inventory(*reservation, false, &mut facilities);
        if let Some(payment) = payment {
            commands.entity(payment.0).try_despawn();
        }
        commands.entity(customer).remove::<(
            ServiceReservation, ServiceProgress, ServicePaymentInFlight,
        )>();
    }

    for (customer, reservation, payment) in &customers {
        if !cancelled.contains(&customer) && facilities.get(reservation.facility).is_err() {
            if let Some(payment) = payment {
                commands.entity(payment.0).try_despawn();
            }
            commands
                .entity(customer)
                .remove::<(ServiceReservation, ServiceProgress, ServicePaymentInFlight)>();
        }
    }
}

#[cfg(test)]
mod classic_service_cancellation_tests {
    use super::*;
    use openzt2_game_data::{AssetId, world_definitions::facilities_and_maintenance::FacilityPaymentTrigger};

    #[test]
    fn direct_despawn_returns_only_the_removed_customers_reserved_stock() {
        let mut app = App::new();
        app.add_observer(release_service_on_customer_despawn);
        app.add_message::<GuestDeparted>()
            .add_systems(Update, cancel_services_for_departed_guests_and_missing_facilities);
        let service = AssetId::from_key("test:service");
        let facility = app.world_mut().spawn((
            ServiceFacility { definition: service, capacity: 2, occupied: 2,
                payment_trigger: FacilityPaymentTrigger::TimedTicks },
            Inventory { available: 0, reserved: 4, capacity: 4 },
        )).id();
        let payment = app.world_mut().spawn_empty().id();
        let customer = app.world_mut().spawn((
            Guest, ServiceReservation { facility, service, inventory_units: 2 },
            ServiceProgress { facility, remaining_ticks: 0 },
            ServicePaymentInFlight(payment),
        )).id();
        let other = app.world_mut().spawn((
            Guest, ServiceReservation { facility, service, inventory_units: 2 },
            ServiceProgress { facility, remaining_ticks: 1 },
        )).id();
        app.world_mut().despawn(customer);
        app.update();
        assert!(app.world().get_entity(payment).is_err());
        assert!(app.world().get::<ServiceReservation>(other).is_some());
        assert_eq!(app.world().get::<ServiceFacility>(facility).unwrap().occupied, 1);
        assert_eq!(*app.world().get::<Inventory>(facility).unwrap(),
            Inventory { available: 2, reserved: 2, capacity: 4 });
        // Normal cancellation removes the reservation before despawn, so
        // the observer must not return the same inventory again.
        app.world_mut().write_message(GuestDeparted {
            guest: other, satisfaction_permille: 500, education_permille: 500,
        });
        app.update();
        app.world_mut().despawn(other);
        app.update();
        assert_eq!(app.world().get::<ServiceFacility>(facility).unwrap().occupied, 0);
        assert_eq!(*app.world().get::<Inventory>(facility).unwrap(),
            Inventory { available: 4, reserved: 0, capacity: 4 });
    }

    #[test]
    fn repeated_departure_and_removed_guest_release_only_one_reservation() {
        let mut app = App::new();
        app.add_message::<GuestDeparted>()
            .add_systems(Update, cancel_services_for_departed_guests_and_missing_facilities);
        let service = AssetId::from_key("test:service");
        let facility = app.world_mut().spawn((
            ServiceFacility { definition: service, capacity: 2, occupied: 2,
                payment_trigger: FacilityPaymentTrigger::TimedTicks },
            Inventory { available: 0, reserved: 4, capacity: 4 },
        )).id();
        let customer = app.world_mut().spawn((
            Guest, ServiceReservation { facility, service, inventory_units: 2 },
            ServiceProgress { facility, remaining_ticks: 1 },
        )).id();
        let other = app.world_mut().spawn((
            Guest, ServiceReservation { facility, service, inventory_units: 2 },
            ServiceProgress { facility, remaining_ticks: 1 },
        )).id();
        app.world_mut().entity_mut(customer).remove::<Guest>();
        for _ in 0..2 {
            app.world_mut().write_message(GuestDeparted {
                guest: customer, satisfaction_permille: 500, education_permille: 500,
            });
        }
        app.update();
        assert!(app.world().get::<ServiceReservation>(customer).is_none());
        assert!(app.world().get::<ServiceReservation>(other).is_some());
        assert_eq!(app.world().get::<ServiceFacility>(facility).unwrap().occupied, 1);
        assert_eq!(*app.world().get::<Inventory>(facility).unwrap(),
            Inventory { available: 2, reserved: 2, capacity: 4 });
    }
}
